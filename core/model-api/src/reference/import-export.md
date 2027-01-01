# Import and export

The model API reference of file formats, imports, meshes, point clouds and exports. [README.md](README.md) lists every topic file.

## Feature definitions

### Mesh bodies in surface operations

A mesh body (triangles without surfaces: STL and OBJ files, the face sets
of IFC files and the meshes of other imported models; `kind` `mesh` in the
`bodies` query) has no surfaces for the operations that intersect, offset
or round faces. The features refuse one before the geometry kernel gets
it (`features/surface_bodies.rs`), with an error naming the body:
`body F5.b0 (from Base1) is a mesh body (triangles without surfaces), which Combine cannot use; it works on solid and surface bodies`.

- Refused where a feature names it: `combine`'s target and tools; the
  `participants` of `extrude`, `revolve`, `sweep`, `loft`, `pipe`, `coil`,
  `helix`, `rib`, `web`, `hole`, `emboss` (its face's body too), `base` and the patterns' features; an
  extent up to its face or the body; the body of `fillet`, `chamfer`, the
  face features (`shell`, `draft`, `offset_face`, `delete_face`,
  `replace_face`, `split_face`), `split_body` and `thread`; a face of it as
  a hole's face, a loft section, a sweep's guide surface, a draft's fixed
  plane, a replace target or a splitting tool; a pattern of its faces; and
  a `mirror` or pattern of bodies with `combine`.
- Left out where an operation takes all bodies (Join, Cut or Intersect
  without `participants`, a cut's `cut_scope` targets, Extrude's automatic
  operation): mesh bodies are not cut or joined, the others are.
- Taken as they are: moves, copies, patterns and mirrors of bodies without
  `combine`, scales, `remove_body`, components, appearances, measurements,
  physical properties, interference (which skips them), Section Analysis
  (which cuts their triangles) and export.

The geometry facade refuses faces without surfaces too
(`detail::require_surfaces`: booleans, unions, fillets, chamfers, face
operations, splits, removed material and joins of near copies, for every
other caller such as the importers): `join: a mesh body (faces without
surfaces) cannot be used; the operation works on solid and surface
bodies`. A tool's contacts take a mesh body as apart, a mesh face's
`face_geometry` is `mesh` (not planar), and a sketch's section of a mesh
face is an error (`mesh_section` cuts a mesh body into sketches instead:
[Mesh sections into sketches](#mesh-sections-into-sketches)).

### Convert Mesh: mesh_convert

A `mesh_convert` feature (`features/mesh_convert.rs`, the conversion
adapted from SolidCraft in `third_party/solidcraft/mesh_convert.rs`; the
application's Convert Mesh panel, and Insert Mesh's Convert to solid)
rebuilds a mesh body as a solid, with `add_feature` and `edit_feature`,
ordinary parameters, preview, Undo and persistence. In its default, the
analytic mode, it takes a mesh of one profile extruded straight (a
constant-section part from an STL or OBJ file) and rebuilds it as a solid
of planar and cylindrical faces; its [Faceted solid](#faceted-solid) mode
takes any closed mesh.

```json
{"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.05}
```

`body` is a mesh body ([Mesh bodies in surface
operations](#mesh-bodies-in-surface-operations)); `tolerance` (mm,
0.000001 to 1; slot `tolerance`) is how far the rebuilt faces may lie
from the triangles; `mode`: `analytic` (the default) or `faceted`. In the
analytic mode the body keeps its uid, name and appearance; the mesh it was
stays as the features before this one left it (suppressed or deleted, the
mesh body is back). Default name `ConvertMesh<n>`.

- The mesh: its vertices within a ten-millionth of its size (at most a
  hundredth of the tolerance) are one; it must be closed and consistently
  oriented (two triangles at every edge), enclose a volume, and have at
  most 50000 triangles.
- The direction: the triangles' normals, those covering most area first
  (at most 16 are tried). Along a direction the triangles at the lowest and
  the highest level are the caps; every other triangle must stand upright,
  the two caps' boundaries projected across the direction must be the same
  loops (at most 50, 8192 corners), and every vertex between the caps must
  lie on them. So a twisted, tapered or stepped mesh is no prism.
- The section: a loop of 12 or more corners on one circle, each chord at
  most 30 degrees and within the tolerance of its arc, is that circle (a
  cylindrical face); other loops are polygons without their corners in a
  line (planar faces), in which a run of three or more chords on one
  circle, each at most 30 degrees and within the tolerance of the arc and
  all turning the same way, is one arc
  (`features/mesh_convert/outline.rs`): a rounded corner between two
  straight edges, or a slot's round end, is one cylindrical face. The arc's
  circle passes through the run's first, middle and last corners, so it
  meets the edges on either side at their corners. A fitted circle or arc
  may not reach across another loop, and the section's volume must agree
  with the mesh's within the tolerance times the boundary's length and the
  height.
- The solid is the kernel's extrusion of the section, so its faces are
  named as an extrusion's after the feature: `<feature>:side(<segment>)`,
  `start(<region>)` at the low cap and `end(<region>)` at the high one. The
  section's edges are curves `c1`, `c2`, … loop by loop: an outer loop
  counter-clockwise from its lowest corner (smallest x, then y, in a frame
  whose x axis is the model axis least along the direction), its holes
  clockwise, a circle one curve (`F4:side(c1[c4,c2])`, `F4:side(c5)`), an
  arc one curve between its neighbours like a line (a rounded rectangle's
  section is `c1`…`c8`, its rounds and straight edges in turn: 4 planar
  and 4 cylindrical side faces and the two caps).
- Refused, with nothing converted: a body that is no mesh body (`body
  F2.b0 (from Extrude1) is not a mesh body; …`), a tolerance out of range
  (also when adding or editing the feature), an open or inside-out mesh, a
  mesh over the budgets, a mesh that is no prism (`the mesh is not a
  supported constant-section prism (one profile extruded straight); no
  geometry was converted`), and an invalid rebuilt solid (`the rebuilt
  solid is not valid (…)`, the kernel checker's findings in words as for
  Faceted solid).

The `.solidcraft` import maps the file's mesh conversions onto it
([.solidcraft import](#solidcraft-import)); the `.f3d` import tries a
conversion step of the file as it within 0.05 mm (so that a mesh's chords
across a round, which lie further than 0.01 mm from it, become one arc),
then within 0.01 mm, then in the Faceted solid mode, each confirmed by the
file's history.

Tests: `core/model/src/features/mesh_convert/tests.rs` (`core.model`: the
conversion on meshes built there, the feature on the mock kernel),
`outline_tests.rs` beside it (a rounded rectangle, a slot, a plate with
rounded corners and a slot through it, arcs that would reach across a
wall), `cli.f3d_reported_enclosure_meshes` (a reported design's converted
meshes: the analytic one with rounded corners and slots has the file's
faces), `cli.mesh_convert` (`tools/cli/tests/mesh_convert.json`: an STL
file's plate through the OCCT kernel), the `.solidcraft` test design
`mesh-convert` (`cli.import_solidcraft`) and `solidcraft::tests`
(`core.import`).

#### Faceted solid

With `"mode": "faceted"` the feature takes any closed mesh (a printed
part's STL file, not only a straight-extruded profile) and makes a **new
solid body** of planar faces (`features/mesh_convert/faceted.rs`):

```json
{"type": "mesh_convert", "body": "F3.b0", "mode": "faceted", "tolerance": 0.01, "angle": "0.5 deg"}
```

- `mode` is written only when `faceted` (a definition without it is
  analytic). `tolerance` (mm, 0.000001 to 1; slot `tolerance`) is then the
  weld tolerance; `angle` (radians, more than 0 and at most 30 degrees;
  slot `angle`, 0.5 degrees when left out) is Faceted solid's only: an
  analytic definition with one is refused. The application's panel starts
  with 0.01 mm and 0.5 degrees.
- **Weld:** vertices within `tolerance` of a vertex kept before them are
  that vertex (the nearest; the first stays where it is); vertices at the
  same point always weld alike. Triangles that welding made degenerate
  are left out. Where that would leave an edge on other than two
  triangles in a mesh whose every edge is on two as it is (close corners
  that no edge joins, as a fine tessellation has them), the mesh keeps its
  topology instead: only edges no longer than `tolerance` collapse,
  shortest first, each while its two corners have no neighbour in common
  but the third corners of the two triangles on it (so every edge stays on
  two triangles), no triangle turns over, and every vertex stays within
  `tolerance` of the one it welded into. `tolerance` is then the most a
  vertex moves. A mesh that is open or not manifold before welding keeps
  the nearest-vertex weld and its counts below.
- **Duplicates:** of triangles on the same three welded vertices one
  stays, either way round (a triangle written twice). Where such a
  triangle that the file has both ways round makes an edge of more than
  two triangles, it is a wall of no thickness (two bodies that touch
  written to one file, or a thin fin that the weld pressed flat) and is
  left out, with every such triangle joined to it across an edge it left
  open: two touching boxes become one solid.
- **Closed and manifold:** every edge must then be on exactly two
  triangles. Otherwise the feature fails saying which, with the counts:
  `the mesh is open (it has holes) after welding within 0.01 mm: edges of
  one triangle only: 3; Faceted solid needs a closed mesh in which every
  edge is on two triangles; Repair Mesh with Fill Holes closes holes up to
  its Largest Hole across` (an open mesh's refusal names that next step),
  `the mesh is not manifold after welding
  within 0.1 mm: edges of more than two triangles: 1 (parts of the
  surface meet at an edge, or lie closer than the weld distance; a
  smaller weld distance keeps such parts apart); …`, or both in one.
- **Orientation:** the triangles are turned to agree with their neighbours
  across every edge, each connected shell outwards; a mesh that cannot be
  oriented (a one-sided surface) and shells that enclose no volume are
  refused, the first with the number of edges across which the triangles
  disagree (`the mesh cannot be oriented: across 3 edges its triangles do
  not agree on a side (a surface with one side only); Repair Mesh removes
  the triangles where the surface turns over onto its other side`), the
  second with their number (`2 pieces of the mesh enclose no volume (double
  layers of triangles with nothing inside); Repair Mesh removes such pieces
  where they are flat, and a smaller Weld Tolerance keeps thin walls
  apart`), or as `the mesh encloses no volume: …` when no shell has any.
  Shells apart become one solid each in the one body.
- **Cavities:** a shell inside another (a hollow part) is a cavity of the
  innermost shell around it, turned to face into the cavity whichever way
  the file had it; a shell inside a cavity is a solid again. So a hollow
  part converts into one solid that exports to STEP. The neutral boundary
  (`boundary::BoundaryBody`) lists them in `cavities` (`[cavity, outer]`
  shell indices), and the OCCT kernel builds each outer shell and its
  cavities as one solid. Shells that cross each other (a corner of one
  inside the other, the rest outside) are refused: `shells of the mesh
  cross each other …`.
- **Slivers:** a triangle whose corner lies within `tolerance` of its
  longest edge (no area within the tolerance, as a coarse weld or a file's
  filled T-junction leaves them) is left out and its neighbour across that
  edge split at the corner, unless that would make an edge of more than
  two triangles, turn a triangle over or make another sliver (four corners
  near one line make a sliver either way round; they are not split back
  and forth). The surface moves by at most the sliver's width. A needle
  (a sliver no wider than the 0.0001 mm within which the geometry kernel
  takes two edges for one) that does not face its neighbour's way within
  `angle` leaves also where the triangles made are slivers, as long as each
  is wider than that; where its corner lies on the neighbour's next edge
  too, the triangle beyond that edge is split as well. Left as a face of
  its own, its sides are one line to the kernel and the solid is not valid.
- **Faces:** neighbouring triangles merge into one planar face while their
  normals lie within `angle` of the first one's (the largest triangle
  first) and their corners within `tolerance` of its plane. Faces are
  planar only: a curved region of the mesh (a round, a hole's wall) stays
  its planar facets, one face per facet that the angle does not merge (no
  cylinder is fitted to a group of faces). The face's plane lies midway
  between its corners along that normal or the triangles' mean normal,
  whichever they spread less along, so that every corner lies within
  `tolerance` of it. A face whose loops of mesh edges cross or touch each
  other in its plane other than at a shared corner, or nest the wrong way
  (the largest loop clockwise seen from outside, another
  counter-clockwise), is folded over a triangle turned against it (a
  sliver turned over by a file's rounded coordinates, a 3MF file's six
  decimals or an STL file's single precision, or by the weld, which the
  sliver step could not split away; left so, the geometry kernel would
  find `a face's boundary crosses itself` or `a face's boundary loops
  cross or lie outside one another`). The triangles on those loops' edges
  become faces of their own, and the rest of the face one face per part
  joined across edges, until no face is folded (a triangle without area
  stays in its face). A face's loops follow its triangles' edges, the
  outer loop first; a run of edges between the same two faces whose inner
  corners lie within `tolerance` of a straight line is one edge, unless
  that edge would cross or touch another edge of either face in its plane,
  join the same two corners as another edge of the face, leave a loop of
  fewer than three edges, or turn its loop the other way round in the
  face's plane than its mesh edges go, each edge taken in the loop's
  direction (a narrow face); it is then the run's mesh edges again.
- **Limit:** at most 500000 triangles (`MAX_TRIANGLES`): `the mesh has
  812345 triangles; Faceted solid takes at most 500000`.
- **The body:** the faces go to `Kernel::boundary_body` (the IFC import's
  builder: one solid per closed shell), adopted under the feature's face
  names `<feature>:import(<n>)` in the face order; the new body is
  `<feature>.b0` (`Body<n>`). The feature fails, converting nothing, when
  a face is left out or a shell is not closed, the kernel finds the solid
  invalid, or its volume (less its cavities') differs from the mesh's by
  more than `tolerance` times the mesh's area.
- **Refusals in words:** faces the builder does not build into a closed
  solid are refused with why, no face or edge numbers: `the 120 planar
  faces of the mesh do not build a closed solid (3 left out; it is open:
  an edge is on one face only; an edge could not be built); no geometry
  was converted`. An invalid solid is refused with what the kernel's
  checker found, e.g. `the faceted solid is not valid (a face's boundary
  crosses itself); no geometry was converted`. The reasons are what the
  checker finds in what was built (`Kernel::validity_problems`:
  `<sub-shape kind> <problem>` keys) and what the builder could not build,
  read from its notes (`face <n>: …`, `edge <n>: …`, `curve <n>: …`,
  `surface <n>: …`), each phrase once (`features/mesh_convert/validity.rs`,
  `notes_in_words`). The builder's first note itself, which numbers faces
  and edges, is the failure's detail for agents only
  (`FeatureError::detail`: `… (the geometry kernel's first note: face 12:
  …)`), and an invalid solid's refusal gives the agents the kernel's
  findings by face (`<feature>:import(<n>)` is face `n`) and those faces'
  measures.
- **The mesh body** stays as it was. `add_feature` (also at a timeline
  position) hides it in the same undo step (`document/mesh_convert.rs`),
  and refuses a faceted conversion that fails with `ConvertMesh1: <the
  reason>`, so that nothing changes and the mesh body stays shown.
  Editing, suppressing or deleting the feature later leaves the mesh
  body's visibility as it is. A Show When condition on the mesh body
  (`visible_when`) stays, but while a faceted conversion of the body is in
  the timeline (suppressed or not) it does not show the body, and the
  body's `warnings` (query `bodies`) say `show when: not followed while
  ConvertMesh1 replaces this mesh body`; once the feature is deleted, or
  edited to the analytic mode, the body follows the condition again.

Tests: `core/model/src/features/mesh_convert/faceted_tests.rs`
(`core.model`: a cube of 12 triangles is 6 faces, a block with a through
hole one solid of the expected volume, a mesh with one triangle removed
refused with its 3 open edges, vertices 0.005 mm apart welded at 0.01 mm,
the feature on the mock kernel with the mesh body hidden and Undo, a mesh
body's Show When condition kept, not followed while converted and
followed again after the delete; duplicate triangles, a wall of no
thickness between two cubes, a cube inside another as a cavity and an
island in it, crossing shells refused, a sliver at a T-junction, the open
and the non-manifold refusal, the checker's problems in words; four
corners near one line not split back and forth, a straight edge that
would cross a slot of its face found, a loop left with two edges found, a
stepped top's plane midway between its corners; a sliver turned over by
rounding split away, a face folded over a turned triangle unfolded into
faces whose loops neither cross nor nest the wrong way, the folded
triangles split, a straight edge that would turn a
narrow face's loop round found whichever way its run goes;
`faces_that_do_not_close_are_refused_in_words`,
the mock kernel's `boundary_left_out`
giving the builder's report).
`cli.mesh_convert_faceted` (`tools/cli/tests/mesh_convert_faceted.json`:
an STL file's plate and a torus's mesh through the OCCT kernel; a box
with a box inside it and two boxes in the same place written to one STL
file each, converted at a weld of 0.1 mm into a hollow solid and a box
that export to STEP and read back with their volumes).
`cli.mesh_convert_faceted_3mf` (`tools/cli/tests/mesh_convert_faceted_3mf.json`):
a block with rounded top edges, a small hole, a narrow slot and a shallow
dimple written to a 3MF file and to an STL file, each read back and
converted at the defaults (0.01 mm, 0.5 degrees) into a valid closed
solid with the design's volume and box; the 3MF mesh with its upward
triangles taken away is refused as open, in words, and stays as it was.

## Import and export

MitCad reads and writes files through three file commands, `import_file`,
`export` and `export_sketch` ([Files](#files)); an agent imports with the
MCP tool `model_import` ([Imports over MCP](#imports-over-mcp)). An
imported STEP assembly comes in as components, and an import into a
design with content comes in inside a component of its own; colours and
names of the file are kept. Drawings and point files come into sketches
(DXF, SVG, point files), and an importer that builds bodies itself adds
them as base features from shapes. The sections after them describe the
exports by format, then the imports of design files with their history
(`.f3d`, FreeCAD, `.ipt`, `.iam`, IFC and others).

### Files

| Command | Fields | Result |
|---|---|---|
| `import_file` | `path` (.step/.stp, .iges/.igs, .brep/.brp, .stl, .obj, .glb/.gltf: [glTF import](#gltf-import), .3mf: [3MF import](#3mf-import), .serp: [.serp import](#serp-import)), `name` (of the feature, optional), `unit_mm` (STL and OBJ: mm per file unit, default 1), `structure` (STEP: `components` default, `base`; [STEP assemblies as components](#step-assemblies-as-components)), `wrap` (into a new component named after the file; default true for STEP, IGES, BRep, glTF and .serp files into a design with content, else false; [Imports into a component of their own](#imports-into-a-component-of-their-own)), `repeated_parts` (bool, default false: Find Repeated Parts on the imported base features in the import's undo step, [Find Repeated Parts](assemblies.md#find-repeated-parts)), `to_origin` (bool, default false: moved so that its box's middle is at the origin in X and Y and its bottom at Z = 0, [Move to origin of an import](#move-to-origin-of-an-import)), `annotations` (STEP AP242, default true: the file's annotations too, [Annotations in STEP AP242 files](#annotations-in-step-ap242-files)) | `uid`, `name`, `bodies`: `uid`, `name`, `kind`; `warnings` when empty bodies were left out; a STEP assembly kept also `structure`, `components`, `occurrences`; wrapped also `component`: `uid`, `name`, `occurrence`; with `repeated_parts` also `repeated_parts`; with `to_origin` also `to_origin`: `offset`, `features`; of a STEP file with annotations also `annotations`: `added`, `names`, `kinds`, `as_notes`, `disagree`, `left_out`, `pictures_only`, `remarks` |
| `export` | `path`, `bodies` (uids or names; all at the marker when left out), `visible` (with no `bodies`: only the bodies the design shows, [Export of the visible bodies](#export-of-the-visible-bodies)), `format` (by extension when left out: `step`, `iges`, `stl`, `obj`, `brep`, `3mf`, `usdz`, `urdf`: a ROS 2 package, [URDF](#urdf)), `schema` (`ap214` default, `ap242`), `unit` (STEP, IGES, STL, OBJ, 3MF: `mm` default, `cm`, `m`, `in`, `ft`; [Mesh files](#mesh-files-in-a-unit-with-a-longest-edge)), `refinement` (STL, OBJ, 3MF, USDZ: `low`, `medium` default, `high` or `{"deviation": mm, "angle": radians, "face_triangles": n, "max_edge": mm}`; see [Mesh refinement](#mesh-refinement)), `ascii` (STL), `colors` (body uid or name: sRGB in [0, 1]), `coordinates` (`design` default, `component`, or `{"frame": <coordinate system>}`: [Coordinate System](construction-measure.md#coordinate_system)), `occurrence` (a path), `design_folder` (USDZ: the folder relative texture paths are relative to, the design file's), `dialect` (3MF: the slicer whose print settings go with the bodies, [Print profiles](printing.md#print-profiles)), `on_bed` (3MF, STL, OBJ: on the print bed faces, [Print bed faces](printing.md#print-bed-faces)), `center`, `drop` and `auto_orient` (on the bed, each true by default: [Centered, dropped and oriented on the bed](printing.md#centered-dropped-and-oriented-on-the-bed)), `spacing` (on the bed: mm between neighbouring pieces beyond their brims, 5 default; [Spacing beyond the brims](printing.md#spacing-beyond-the-brims)), `occurrences` (every format, per body: the placements written, [Coordinates and placements of exports](#coordinates-and-placements-of-exports)) and `whole` (3MF: the occurrences sent whole, [Export by occurrences](#export-by-occurrences)), `animation` (USDZ: time-sampled placements, [Animated USDZ](#animated-usdz)), `print_colors` (USDZ: the print colours by height, [Filament changes at print heights](printing.md#filament-changes-at-print-heights)), `print_textures` (3MF, STL: the relief of the bodies' print appearances, false by default; with `design_folder` for images beside the design, [Print appearances](printing.md#print-appearances)), `annotations` (STEP AP242: the annotations the design shows, true by default there; true is refused for every other file) and `hidden_annotations` (bool, default false: the hidden ones too; [Annotations in STEP AP242 files](#annotations-in-step-ap242-files)) | `path`, `format`, `bodies` (uids); a STEP AP242 file of a design with annotations also `annotations`: `written`, `names`, `hidden`, `rolled_back`, `broken`, `not_exported`, `not_data`, and `warnings`; 3MF also `meshes`, `skipped`, and with `dialect` `dialect`, `filaments`, `warnings`, `printed` ([Print profiles](printing.md#print-profiles)), `filament_changes` (the events written); USDZ also `materials`, `skipped`, `warnings`, and with `animation` `animation` (`fps`, `start`, `end`, `frames`, `moved`) |
| `export_sketch` | `sketch` (uid or name; of a shared name the only sketch, [Feature names are not unique](core.md#feature-names-are-not-unique)), `path` (.dxf, or .igs or .iges for the curves as wire geometry, [IGES](sketch-geometry.md#a-sketchs-curves-in-an-iges-file)), `version` (`r2000` default, `r12`), `units` (the file's length unit, `mm`, `in`, … as `set_units` reads them; the design's when left out, [DXF exports](#dxf-exports)), `construction` (bool, default false: also the construction curves and center lines, on the layer `construction`; [DXF exports](#dxf-exports)), `points` (bool, default true: the free-standing points as POINT entities on the layer `POINTS`; [DXF exports](#dxf-exports)) | `path`, `entities`, `units` (the unit written), `construction` (whether construction geometry was written), `points` (whether the points were written); of an IGES file `path`, `format` (`iges`), `curves`, `units`, `construction`, `points` (false) |

- `import_file` adds one base feature: a body per STEP part or solid,
  IGES solid, BRep compound member or OBJ object, one mesh body for STL;
  a STEP assembly comes in as components instead unless `"structure":
  "base"` ([STEP assemblies as
  components](#step-assemblies-as-components)). Into a design that
  already has content, a STEP, IGES, BRep, glTF or .serp file comes in
  inside a new component named after the file unless `"wrap": false`
  ([Imports into a component of their
  own](#imports-into-a-component-of-their-own)). Bodies keep the file's
  names and colours, a body's colour as its appearance, and faces a STEP
  or IGES file colours otherwise than their body get face appearances in
  their colours ([Colours of STEP and IGES
  files](#colours-of-step-and-iges-files)); STEP names written in a code
  page are decoded ([STEP names in a code
  page](#step-names-in-a-code-page)). `source` is the file name. One undo
  step (`Import bracket.step`).
- Empty bodies (a part without geometry) are left out, each with a
  warning that names it (`body 1 (Screw) is empty: left out`, counting
  the file's bodies from 0); a file of only empty bodies is refused
  (`… has only empty bodies (n): nothing to import`). The
  [shape API](#base-features-from-shapes) and the importers' fallbacks
  refuse an empty body, as their bodies are counted by index.
- Stopping an import: the file is read under the document's monitor. A
  STEP or IGES read parses the file first, which cannot be stopped, then
  transfers it into shapes, which the monitor stops: the user's cancel
  fails the command as `the computation was canceled`, and the memory
  guard of model commands (where the process turned it on) with `the file
  could not be imported because it needs more memory than the system has
  left: the import was stopped at … before the system would end the
  process, and the design is as it was before the import`. Either way
  nothing of the file is in the design.
- An import that fails after it began to change the design (a part of it
  that cannot be made, a cancel, **Move to origin** or **Find Repeated
  Parts** that fails) is taken back as a whole: the design and its undo
  steps are as before the command, and Redo offers the step it offered
  then, never the import that failed (`Document::taken_back_if_failed`,
  `core/model/src/document/redo_aside.rs`). Tests:
  `import_failed_redo_6775_tests.rs` in `core/model-tests/files-exchange`
  and `core/model-tests/files-formats`.
- `export` writes the bodies with their display names and colours (for
  3MF `colors`, else the colours of imported bodies; for STEP, IGES and
  OBJ `colors`, else each body's look as the view shows it, so that every
  body has a colour ([STEP, IGES and OBJ
  colours](solid-features.md#body-colours-in-step-iges-and-obj-files));
  USDZ writes the bodies' appearances, [USDZ](#usdz)); STEP and IGES also
  the faces' appearances as the faces' colours ([Colours of STEP and IGES
  files](#colours-of-step-and-iges-files)). Mesh bodies go only to STL,
  OBJ, BRep, 3MF and USDZ. It changes nothing (no undo step,
  `recomputed` 0).
- `export_sketch` writes the sketch's curves in sketch coordinates and in
  the design's length unit (`$INSUNITS` set to it; `units` names another,
  [DXF exports](#dxf-exports)), each curve segment of its profiles once.
  Periodic splines are not written. Construction curves and center lines
  only with `construction`, the free-standing points unless `points` is
  false ([DXF exports](#dxf-exports)). Its texts and QR codes are written
  as their outlines
  ([texts](sketch-geometry.md#explode-text)).

### Imports over MCP

`import_file` is a file command, which MCP's `model_command` refuses
(`{"cmd": "import_file", ...}` is refused with a pointer to
`model_import`). An agent imports a mesh or CAD file with the MCP tool
`model_import` instead (`docs/mcp.md`, "Mesh and CAD files:
model_import"). It runs `import_file` on a file the connection may read:
in the headless server's workspace, or live in a folder for designs.
Instead of a path, it takes the file's bytes in base64 (`data`, at most
4 MiB of file) with `filename`. Those bytes are written to a private file
named `filename`, imported and removed, so the base feature's `source`
and the undo step (`Import ramp.stl`) name the file as the agent sent it.

`name`, `unit_mm`, `wrap` and `annotations` are `import_file`'s, passed on as
they are.
The formats are `import_file`'s ([Files](#files)); the imports of
designs with their history are not among them. The answer holds
`import_file`'s result. Live, the import is one undo step labelled
(agent).

Code: `core/mcp/src/model_import.rs`, `core/ffi/src/mcp/model_import.rs`,
`app/MainWindowMcp.cpp` (`MainWindow::mcpImport`). Tests: `core.mcp`
(`model_import_tests.rs`), `cli.mcp`
(`test_model_import_by_path_and_inline`) and the live flow
(`tools/ui-mcp-live.py`, `check_live_import`).

### STEP assemblies as components

A STEP file whose product structure places parts (two placed parts or
more in all) comes in through `import_file` as components unless
`"structure": "base"` (code: `core/model/src/exchange/assembly_import.rs`,
the reader `geometry/io` `read_step_structured`, the kernel's
`read_file_structure`):

- Each distinct part of the file (a product with a shape) is one
  component, named after the product, holding its bodies once in the
  part's own coordinates, as one base feature (`source` the file name);
  a part of several solids gives a body per solid, named as for one
  base feature. Each instance is an occurrence of that component with
  the instance's placement. A sub-assembly is a component whose
  occurrences are placed in it, made once however often it is placed.
  The file's top assembly is the design: its instances go into the
  active component (or into the component the import is wrapped in,
  [Imports into a component of their
  own](#imports-into-a-component-of-their-own)); a file of several top
  shapes places each once where it is.
- So repeated parts share their B-rep: the `bodies` query lists each
  part's bodies once, the `instances` query each placed copy, the design
  file holds each part's data once, and the view meshes it once.
- Colours: a part's bodies keep the colours of the part and its solids;
  when every instance of a part gives it the same colour, that colour
  (instance colours come first, as for one base feature); otherwise a
  body without a colour takes the first an instance gives. Each colour
  becomes the body's appearance ([Colours of STEP and IGES
  files](#colours-of-step-and-iges-files)).
- An instance whose location is not a rotation and a translation (a
  mirror or a scale) gets a component of its own holding the part's
  bodies moved there, placed at the identity.
- Empty bodies and parts are left out with warnings (`Pin: body 1 is
  empty: left out`, `Label is empty: left out`); a file of only empty
  parts is refused. An assembly placed inside itself is left out where
  it repeats, with a warning.
- One undo step (`Import machine.step`); a failure undoes what was made.
  All parts are placed in one edit, and the faces' colours are set in one,
  so that an assembly of thousands of parts takes memory by its size: an
  edit for each placement kept a copy of the whole definition each and
  ended the program on a large file.
- The result: `uid` and `name` of the first part's base feature,
  `bodies` (every part's, once), `"structure": "components"`,
  `components` (in the order they were made: `uid`, `name`,
  `occurrences` (uids), `feature` (the base feature, null for an
  assembly), `bodies` (count)), `occurrences` (the count placed), and
  `warnings` when something was left out. A file without such a
  structure, and `"structure": "base"`, give the result of one base
  feature, without `structure`.
- IGES, BRep, STL and OBJ files are read as one base feature whatever
  `structure` says.
- Moving what an import made: a `move_occurrence` of the component an
  import wraps the file in, or of one of the file's occurrences, moves
  that occurrence alone, wherever the import was placed (also into the
  active component of a BUILD frame); a move inside a component the file
  places twice (its sub-assembly) moves that part in every placement of
  the component, as for any shared definition. A file imported twice
  gets components of its own each time, so a move in one import leaves
  the other where it is. Test: `core.model.build-frames`
  (`move_imported_tests`).

The query `{"query": "file_structure", "path": "machine.step"}` answers
`{"assembly": true}` for a STEP file with two assembly usages or more
(it reads the file as text, without the kernel), so that an application
can offer the choice first; other files: `false`. It also answers
`annotations`, whether a STEP file has annotations as data
([Annotations in STEP AP242
files](#annotations-in-step-ap242-files)), `wrap`,
whether `import_file` would wrap the file in a component of its own
([Imports into a component of their
own](#imports-into-a-component-of-their-own)), and `content`, whether the
design has content (a feature, a sketch too, or a component; a new
design's empty Component1 is none), for any file: the app asks **Where
to Import** for a design file of another format (`.ipt`, `.iam`, `.f3d`,
`.FCStd`) only then, or when several files come in at once ([Design files
of other formats as
components](#design-files-of-other-formats-as-components)). A STEP file
that cannot be read is an error; a file of another format is not read.

Tests: `geometry.io.step` (`test_step_assembly_structure`: a nested
assembly written through OCCT), `core.exchange`
(`test_step_assembly_import`: MitCad's own export of a part placed four
times and a sub-assembly placed twice, imported as components, the
sub-assembly one component placed twice ([STEP files of the component
tree](#step-files-of-the-component-tree)), and as one base feature, the
design file holding each part once), `cli.step_assembly_scale` and, through
the window, `app.ui-windows-step-assembly-scale` (a generated file of 6720
products and 8891 placements, 11 deep, `tools/cli/step_assembly_scale.py`)
and `ui-step-assembly-scale` (Linux, a quarter of it), and the
model's `import_file_keeps_a_step_assembly_as_components` and
`a_large_assembly_is_placed_in_one_edit`.

### Imports into a component of their own

A file that holds many parts mixes with what the design already holds
when its bodies or components go straight into the active component, so
an import into a design with content keeps the file together:

```json
{"cmd": "import_file", "path": "bracket.step"}
```

- With `wrap` true, `import_file` makes a component named after the file
  without its directories and extension (`bracket` for
  `/models/bracket.step`; a name already used gets a suffix, `bracket
  (1)`), places one occurrence of it in the active component at the
  identity, and puts the import inside it: the base feature of a part
  file, or the top instances of a [STEP
  assembly](#step-assemblies-as-components), whose components are made
  as without the wrapping. One undo step with the import (`Import
  bracket.step`); a failed import leaves nothing, and a file that cannot
  be read makes no component.
- `wrap` defaults to true for a STEP, IGES, BRep, glTF or .serp file (by
  the extension) imported into a design that has content: a feature (a
  sketch too) or a component. An empty design, such as the new one a file
  is opened as or a new design whose only component is its empty
  Component1 (New Design: the file goes into Component1, the active
  component), takes the file as it is, and STL, OBJ and 3MF files come in
  as bodies of the active component. `"wrap": false` imports into the
  active component; `"wrap": true` wraps any file.
- The result adds `component`: `uid`, `name` and `occurrence` (the
  occurrence placed).
- The `file_structure` query answers `wrap` beside `assembly`: the
  default the import would take for that file in this design, so that an
  application can ask first (the app's **Where to Import**,
  `app/COMMANDS.md`).

Tests: `import_file_wraps_a_file_in_a_component_named_after_it` and
`a_new_design_with_its_empty_component1_takes_a_gltf_file_as_it_is`
(`core/model-tests/files-exchange` and `core/model-tests/files-formats`)
and `core.exchange` (`test_step_assembly_import`).

### Move to origin of an import

`import_file` with `"to_origin": true` moves what the file brought by one
translation, so that the box around all of it has its middle at the origin
in X and Y and its lowest point at Z = 0, in the coordinates of the
component it went into (Insert Mesh's **Move to origin**,
`app/COMMANDS.md`: an STL or OBJ file made elsewhere often lies far from
the origin):

```json
{"cmd": "import_file", "path": "scan.stl", "to_origin": true}
```

- The box is of everything the import put into that component: its bodies
  (the kernel's box of each shape, `placed_box` of `physical_extent.rs`)
  and the occurrences it placed there, each with its component's bodies
  and sub-occurrences where the occurrence places them (a 3MF file's part
  placed more than once, an assembly's top instances, a wrapped import's
  one occurrence). Several bodies or components of one file move
  together, keeping their places relative to each other; translation only.
- The move is a timeline feature the user can see, edit or delete: a Move
  (`move`, `translate_xyz` with the offset as numbers) of the bodies, and
  a Move of occurrences (`move_occurrence`, the same translation) when the
  import placed occurrences there, both in that component. A body keeps
  its id, so that a later Convert Mesh of it (Insert Mesh's Convert to
  solid) comes after the move, and the solid and its kept mesh body stay
  together.
- One undo step with the import (`Import scan.stl`). Nothing is added
  when the box is at the origin already (within 1e-9 mm).
- The result adds `to_origin`: `offset` (mm, `[x, y, z]`) and `features`
  (`uid` and `name` of each move added; empty when none).
- Refused in words, the import taken back: an import with nothing that has
  an extent (`the imported file has nothing with an extent to move to the
  origin`), a move that fails (`the imported file could not be moved to the
  origin: …`), and `to_origin` with `repeated_parts` (`Move to origin and
  Find Repeated Parts cannot both be part of one import`: Find Repeated
  Parts makes occurrences of bodies the move would take).
- Without `to_origin` (the default) the file lands where it lies.

Code: `core/model-api/src/import_to_origin.rs` (`ImportedHere`,
`move_to_origin`), called by `import_file_command` (`exchange.rs`).

Tests: `core/model-tests/files-exchange/src/import_to_origin_5435_tests.rs`
(an STL box around (500, 300, 120) mm comes in with its box from
(-20, -10, 0) to (20, 10, 40) mm by one Move, one undo step with the
import; without the option it lands as the file has it; at the origin
already no move; with `repeated_parts` refused; a 3MF file's two parts
apart move as one and keep their distance; a 3MF file's plate and a pin
placed twice: a Move of the plate's body and a Move of the pin's
occurrences) and the UI test `ui-mesh-to-origin-test.sh` in `tools/`.

### Design files of other formats as components

An `.ipt` part, an `.iam` assembly, an `.f3d`/`.f3z` design or a FreeCAD
document is imported with its history by the application's import
process into a design of its own (`import_ipt`, `import_f3d`,
`import_fcstd`, ...). Brought into the open design instead of opening as
a new one (the app's **Where to Import**, `app/COMMANDS.md`), that design
becomes a component through existing commands, with no command of its
own:

- `insert_component` with `"link": false` of the imported design written
  to a temporary file named after the imported file (`name`: the file's
  name without its extension): a copy with its history, its parameters,
  its bodies' materials and an assembly's components (an `.iam` file's
  structure as a subassembly); or, in a project with versions, with
  `"link": true` and `base` of the design written as a `.mitcad` file of
  its own next to the open design, linked so that several designs share
  it. A `transform` places it where a file was dropped.
- Several files at once: each after the first moved along X with
  `set_occurrence_transform` so that its placed bodies' boxes (the
  `instances` query's `bbox`) start 10 mm past those of the files placed
  earlier.
- `merge_undo` from the undo depth at the start of the first file makes
  the whole import one undo step, `Import part.ipt` (one file) or `Import
  3 files`; one undo takes every component out again.

Test: `cli.import_into_design` (`tools/cli/tests/import_into_design.json`:
two `.ipt` test parts imported and saved, inserted as copies into one
design and merged into one step: their components with their features
and the part's material, and undo takes both out).

### Colours of STEP and IGES files

A STEP or IGES file colours bodies (a part's, solid's or instance's
colour) and may colour single faces of a body otherwise than the body (a
surface or generic colour on the face). An import shows both as
appearances, and an export writes them back as colours, so that a design
round-trips; every format read and written through the XCAF documents
does this (STEP and IGES; the mesh formats STL and OBJ read and write the
body's colour only; 3MF and glTF files give their bodies appearances of
their own, [3MF import](#3mf-import), [glTF import](#gltf-import)).

#### Body and face colours on import

- **The body's colour** is its part's, solid's or instance's colour, else
  the colour most of its faces have; the base feature keeps it
  (`bodies[i].color`). Each body with a colour gets the document
  appearance of that colour; a body without a colour keeps its
  material's look.
- **Faces of their own colour:** the reader gives, per body, the faces
  whose own colour differs from the body's, by the face's index in the
  body's shape (`ImportBody::face_colors`; IGES faces that are sewn into
  bodies keep their colours through the sewing, and a body sewn from
  single faces takes the colour most of its faces have). The base feature
  names face `i` of its bodies `<feature>:import(<first_face + i>)`; each
  body's faces of one colour get the appearance of that colour with one
  `set_face_appearance`. A face of the body's own colour (to the byte)
  gets none.
- **The appearances:** each colour becomes one document appearance named
  `Imported color <r> <g> <b>` (its sRGB bytes, 0 to 255) in that
  colour, made once for all the bodies and faces of the import that have
  it (to the byte); one of the design's of that name and colour is used
  again. The appearances are made before the base features and set on
  the bodies in the change that adds the features, all in the import's
  one undo step (`Import bracket.step`), so that the import's recompute
  is its last: the command's `recomputed` counts the features the import
  evaluated.
- Both ways of opening a STEP file do it: one base feature
  (`import_file`, `"structure": "base"`, also IGES, BRep, STL and OBJ)
  and the components of an assembly (`"structure": "components"`),
  wrapped in a component of their own or not.
- Only imports make appearances: `add_base_feature` with `"color"` keeps
  the colour in the feature only.
- The `bodies` query lists the body's `appearance` (and its faces'
  `face_appearances`); the base feature keeps the colour, which exports
  write.
- Warnings: a face index the body does not have is counted (`Block: 1
  faces of their own color not found in the body: left in the body's
  color`); a face appearance that cannot be set is a warning too; a body
  appearance that cannot be made is a warning (`Board: its color: …`)
  and the body keeps its material's look.

A circuit board exported with its board and connectors coloured (each
part's solid in its colour, most faces of a connector overridden in
another) thus shows the board green and the connector in its colour with
its grey faces, as components or as one base feature. Its parts without
geometry (a curve set of one point) are left out with the warnings
`<part>: body 0 is empty: left out` and `<part> is empty: left out`
(components) or `body <i> (<part>) is empty: left out` (one base
feature).

#### Face colours on export

`export` to STEP or IGES (also [STEP files of the component
tree](#step-files-of-the-component-tree)) writes the faces of a body with
appearances of their own in their appearances' display colours
(`ExportBody::face_colors`, by the face's index in the kernel's face
order) as surface colours on the faces, beside the body's colour; 3MF
writes them on the faces' triangles ([3MF](#3mf)), the other formats
leave them out.

Tests: `files::face_colors_2313_tests` (mock kernel: the faces'
appearances and the one undo step, a file without face colours without
face appearances, a face the body does not have, the colours written to
STEP, IGES and a component tree but not OBJ, and read back with the same
appearances, the body's colour as its appearance beside its faces'),
`files::body_colors_2423_tests` (mock kernel, a circuit board's
colouring: the bodies' and faces' appearances as components and as one
base feature, the part placements, the two warnings, the one undo step,
the appearances used again by a second import, a body without a colour
without an appearance, the command's `recomputed` count flat and as
components), `geometry.io.face_colors` (`test_face_colors`: a STEP file
whose block has one green face, as another program writes it, read with
that face's colour; written again as a part, an assembly's part placed
twice, a part of a component tree and an IGES file of solids and of
faces, read back the same) and `core.exchange`
(`test_base_features_from_shapes`: a coloured body written to STEP comes
back with the appearance of its colour).

### STEP names in a code page

A STEP import reads a name written with STEP's escapes (`\X2\…\X0\`,
`\S\`), in ASCII or as raw UTF-8 bytes as it is. A name whose raw bytes
are not valid UTF-8 (written in the writer's own code page) is decoded
with one of GBK, Shift-JIS, CP1252 (Western European), CP1250 (Central
European), ISO 8859-2, CP1251 (Cyrillic), CP1253 (Greek), CP1254
(Turkish) and CP1257 (Baltic), one for the whole file; a name that one
cannot decode stays as read. Only names change: the geometry, colours
and assembly structure are read the same whatever the code page. The
source encoding is not chosen by hand.

#### Choosing the code page of a file

1. The code page of the user's language, when it decodes every such name
   and its reading has no point against it (below). The app passes the
   system's locale at its start; without it (the CLI) the environment's
   (`LC_ALL`, `LC_CTYPE` or `LANG`, the first set that names a language)
   is used. CP1250 for Hungarian, Czech, Polish, Slovak, Slovenian,
   Croatian, Romanian, Bosnian, Albanian and Serbian in Latin letters;
   CP1251 for Russian, Ukrainian, Belarusian, Bulgarian, Macedonian,
   Serbian in Cyrillic and the other Cyrillic ones; CP1253 for Greek;
   CP1254 for Turkish and Azerbaijani; CP1257 for Lithuanian, Latvian and
   Estonian; GBK for Chinese in simplified characters; Shift-JIS for
   Japanese; CP1252 for English, German, French and the other Western
   languages.
2. Else GBK or Shift-JIS, the first that decodes every such name. A
   double-byte character between two ASCII letters does not decode, nor,
   in GBK, one whose second byte is an ASCII letter next to an ASCII
   letter: the Hungarian `Zsámoly` written in CP1250 is no GBK name
   `Zs膵oly`. Chinese and Japanese names (runs of their characters, beside
   digits, spaces and hyphens) decode in GBK or Shift-JIS. So Shift-JIS
   bytes that also make GBK characters are read as GBK unless another
   name of the file rules it out or the user's language is Japanese, and
   a Cyrillic or Greek file whose names happen to make GBK characters is
   read as GBK unless the user's language names its page.
3. Else the single-byte page that decodes every such name with the fewest
   points against it: each letter outside ASCII foreign to the page's
   language closest to the file's letters (`á`, `é`, `õ`, `û` are no one
   language of CP1252, `á`, `é`, `ő`, `ű` are Hungarian in CP1250), each
   symbol outside ASCII between two letters or next to another character
   outside ASCII (`¦l±sk` for Polish `Śląsk` in ISO 8859-2), each Greek or
   Cyrillic letter next to an ASCII letter. A tie goes to the page of the
   user's language, else to the earlier in the list above (`Tõr` in
   CP1252 without a language, `Tőr` in CP1250 with Hungarian).
4. Else the page that decodes the most names (the earlier on a tie).

#### The log line of STEP names

The choice goes to the log when a name is not ASCII: `STEP names: GBK (12
of 40 names not ASCII)` names the page (`CP1250`, `ISO-8859-2`, …) and
counts the file's non-empty texts (names, ids, descriptions). `2 in
UTF-8` and `1 not decoded, kept as read` follow after a semicolon when
there are such, separated by a comma when there are both (`STEP names:
GBK (14 of 40 names not ASCII; 2 in UTF-8, 1 not decoded, kept as
read)`).

Code: `recode_step_names` (`geometry/io/src/step_names.cpp`),
`set_step_name_language` (`geometry/io/include/mitcad/io/step.hpp`),
`app/main.cpp`. Tests: `geometry.io.step` (`test_step_name_code_pages`;
`test_step_name_recoding`: Hungarian with and without the language, the
tie, Polish, Russian, GBK, Shift-JIS, CP1252, UTF-8 and escapes;
`test_step_name_central_european`: a Hungarian file imported with and
without the language).

### DXF into sketches

| Command / query | Fields | Result |
|---|---|---|
| `sketch.import_dxf` | see [Sketch commands](sketch-geometry.md#sketch-commands) | |
| `dxf_info` query | `path` (.dxf) | `unit` (`mm`, `in`, …, or null when the drawing names none), `unit_mm` (null when none), `entities`, `layers` (those with entities, in the layer table's order: `name`, `entities`, `visible` (false when off or frozen), `bounds`), `bounds` {`min`, `max`} of all entities, in drawing units |

`sketch.import_dxf` (Insert DXF in sketch mode, and Open of a `.dxf` as a
new design, which inserts with it) reads lines, arcs, circles, ellipses
and elliptical arcs, splines (control points with knots and weights, or
fit points), points and text (`mitcad-dxf`: polylines are split into
lines and arcs, block references expanded), converted to millimetres.
End points and centres closer than 1e-6 mm become one sketch point, so
joined curves stay joined; nothing is constrained or dimensioned. Two
loose curve ends (ends no other curve meets) closer than 1e-4 mm, each
the other's nearest end, are one point too (a flat blank's outline whose
corner another program left open by 1e-5 mm makes a profile); a line's
end moves onto the other curve's. Ends farther apart, an end beside a
joint of other curves and ends of one curve stay apart, so an open
contour stays open. `warnings` lists what the reader approximated and
entities left out (one that cannot be a curve leaves the rest of the
drawing). A drawing with nothing a sketch can hold is refused.

#### Splines in the form the geometry kernel builds

The geometry kernel, which builds a sketch's profiles and through which
the view draws its curves, takes a B-spline whose inner knots repeat at
most `degree` times and whose end knots at most `degree + 1` times. A
drawing may hold more: a chain of Bézier pieces written as one spline,
each piece with end control points of its own (its inner knots
`degree + 1` times), or an end knot repeated once more than a clamped end
needs. Each spline by control points comes in as the same curve in the
form the kernel builds (`core/sketch/src/dxf_spline.rs`,
`kernel_pieces`), so its curves are there after Finish Sketch and when
the sketch is edited again:

- knots closer than a billionth of the parameter range (at least of 1)
  are one, as the view groups them;
- an end knot repeated more than `degree + 1` times loses the extra
  copies with the control points they leave without influence;
- at an inner knot repeated more than `degree` times, where the control
  points on its two sides meet (within the insertion's 1e-6 mm) the
  sides are one spline with the knot there `degree` times and one control
  point (the later side's weights scaled so that its shape stays); where
  they do not meet, the spline is split there into two splines, each
  with ends of its own that join other curves as any spline's ends do;
- a piece whose control points all lie at one place is left out.

Splines the kernel takes are kept as drawn. What cannot be a curve at all
is left out with its reason in `warnings` (`entity 3 (layer 0): a spline
with a weight that is not positive`, `… whose knots decrease`, `…
without length`), and the rest of the drawing is inserted. A fit point
spline with a fit point at the place of the preceding one takes it once,
and an elliptical arc whose ends meet is nearly all round the ellipse (a
sliver is left out, `an elliptical arc too short to keep`).

#### Block references in DXF files

Block references are expanded as they are read, never stored per cell:
an `INSERT` array reads at most 100 000 cells
(`mitcad_dxf::MAX_ARRAY_CELLS`, its first whole rows), and one read
places at most a million entities and block references
(`mitcad_dxf::READ_BUDGET`), counting a block's contents once per
reference to it at every level, as the `.dwg` import counts its
occurrences. A warning names each array cut short and a spent budget;
`dxf_info` and `sketch.import_dxf` read the same way, so both stay
bounded in memory and time.

Tests: `core/sketch/src/dxf_spline_4682_tests.rs` (a Bézier chain one
spline, a rational one keeping both sides' shape, a jump two splines, an
extra end knot, knots a billionth apart, splines the kernel takes kept as
they are, each the same curve at 200 parameters; refusals told and the
rest inserted) and
`core/model-tests/sketch/src/sketch_dxf_finish_4682_tests.rs` (in a new
Hybrid and a new Component design: a polyline with bulges, an arc, a
circle, the two chains and a fit point spline inserted with the lower
left corner at a point, Finish Sketch's `merge_undo` and `recompute`, the
sketch edited again: every curve has its geometry, every spline knots the
kernel builds, the outline a profile).

### SVG into sketches

| Command / query | Fields | Result |
|---|---|---|
| `sketch.import_svg` | `sketch`, `path` (.svg), `scale` (sketch mm per mm of the drawing, default 1), `at` (where the drawing's lower left corner goes, default [0, 0]), `angle` (radians, counter-clockwise, default 0), `flip_x` and `flip_y` (mirrored left to right, top to bottom, default false), `stroke_outline` (default false: stroked paths also as bands of their stroke width) | as other edits, and `curves`, `points` (shared points made), `text_count`, `bands` (strokes made bands), `filled` (the keys of the sketch's regions the drawing paints), `size` ([w, h] mm), `warnings`, `region_count` (as Insert DXF's); undo step `Insert SVG into Sketch1` |
| `svg_info` query | `path` (.svg) | `size` ([w, h] mm at scale 1), `shapes`, `paths`, `filled` and `stroked` (shapes), `texts`, `warnings`; for placing it (Insert SVG's corner handles) at scale 1 with `at` [0, 0]: `box` ([[x, y], [x, y]], its lower left and upper right corners: the viewport's, along an axis without a viewport size the content's), `preview` (polylines `[[x, y], …]`: each subpath sampled, a closed one back at its start, each text as the box it takes about, 0.6 of its height per character), `preview_complete` (false when the drawing has more than 50,000 preview points: the lines up to there). Everything of the drawing at a `scale` k and an `at` a is at a + k q for its point q here, with an orientation at a + k R F q (F the flips, R the turn by `angle`) |

`sketch.import_svg` (`sketch/svg.rs`) reads `path`, `rect` (rounded
corners too), `circle`, `ellipse`, `line`, `polyline`, `polygon`, `text`
(with its spans' text: a sketch text at its anchor, `font-size` high, in
its first `font-family`, aligned by `text-anchor`) and `use` (of an
element or a `symbol`), through groups and their `transform`s, with
`fill`, `fill-rule`, `stroke`, `stroke-width`, `display` and
`visibility` from attributes and `style` attributes (style sheets are
not read: a warning). Images and foreign objects are left out with a
warning.

A `use` of an element that holds the use itself, directly or through other
uses, is left out with the warning "a use of an element that holds the use
itself is left out"; the rest of the drawing is read. A drawing whose uses
repeat more than 1,000,000 elements, path pieces and characters of text in
all (long attributes count too) is refused ("the SVG drawing's use elements
repeat too much to be read").

A DOCTYPE is read, the SVG 1.1 declaration as drawing programs write it
and an internal subset with its entities: nothing outside the file is
fetched (a use of an external entity is refused as not valid XML), and a
file whose declared entities would expand to more than 16 MiB in all, or
nest deeper than 10, is refused ("it is not an SVG drawing: its entity
declarations expand to too much text"). A file that is not valid XML is
refused in those words ("it is not an SVG drawing: the file is not valid
XML"); the parser's own text is the error's detail, for agents and the
log.

- Geometry, exactly: lines are lines; quadratic and cubic Bézier pieces
  are splines of degree 2 and 3 with the same control points, each piece
  a spline of its own; elliptical arcs and circles are arcs and circles
  of the sketch where the drawing's transforms keep them round, and
  elliptical arcs and ellipses where they do not
  (`preserveAspectRatio="none"`, a non-uniform `scale`). End points
  closer than 1e-6 mm are one sketch point.
- Units: a user unit is a millimetre, unless the root `svg` has a
  `viewBox` and a `width` or `height`: the viewBox then fills that size
  (`mm`, `cm`, `in`, `pt`, `pc`, `px` at 96 per inch; a plain number is
  millimetres), uniformly and centred unless `preserveAspectRatio` is
  `none`. Absolute lengths inside the drawing follow the same scale.
  `scale` multiplies it all. The drawing's y runs down, the sketch's up;
  its viewport's lower left corner (or its content's, without a size)
  goes to `at`.
- Orientation: `flip_x` mirrors the drawing left to right and `flip_y`
  top to bottom, in its own directions; `angle` then turns it
  counter-clockwise. Both are about its own lower left corner, which stays
  at `at` whatever the orientation (after a flip the drawing lies on the
  other side of it). Along x that corner is the viewport's left side, or
  the drawing's x = 0 without a width. Curves keep their kind and exactness,
  bands their width. A text stays a sketch text: turned by its `angle`, and
  for one flip with `flip_x` and the opposite `align`, so that it is
  mirrored about its anchor. `size` is the drawing's own width and height
  at `scale`, before the turn.
- `filled`: each region of the sketch after the insert is tested at a
  point inside it against every filled shape by its `fill-rule`
  (`nonzero`, the default, counts the windings of its subpaths;
  `evenodd` their crossings), and with `stroke_outline` against the
  bands, so a logo's letters with their counters or a ring with its hole
  extrude as drawn when Extrude takes the `filled` regions.
- `stroke_outline`: a stroked path also becomes the band of its stroke
  width (the sketch's offset by half the width to both sides, round at
  corners; square ends on an open path); a path that is only stroked
  then leaves its middle line out. Without it a stroked path is its
  middle line. A band whose offset fails (a curve tighter than half the
  width) is left out with a warning.
- A drawing with nothing a sketch can hold is refused.

### Point files into sketches

| Command / query | Fields | Result |
|---|---|---|
| `sketch.import_points` | `sketch`; `path` (a `.csv`, `.txt` or `.dat` file) or `text` (its text: nothing is read); `as` (`spline`, the default, or `points`); `scale` (the file's numbers in the design's length unit, times this; default 1); `at` (where the file's origin goes, mm, default [0, 0]; an airfoil's leading edge); `closed` (default: when the first and last points coincide; refused for an airfoil); `tolerance` (mm; default the larger of 0.01 mm and half the file's last decimal place times `scale`, or times the chord for an airfoil); `airfoil` (default: when the file is one; false reads an airfoil file as plain points); for an airfoil `chord` (mm, default 100, in place of `scale`), `angle` (the angle of attack, radians, default 0: positive raises the leading edge), `pivot` (the share of the chord that `at` places and `angle` turns about: 0 the leading edge, the default; 0.25 the quarter chord), `flip` (mirrored across the chord, default false), `close_trailing_edge` (default true) | as other edits, and `curves` and `points` (how many were made), `spline`, `closing_line` and `leading_edge` (their ids or null), `fit` (`through`, `least_squares` or null for points), `control_points` (a fitted spline's), `fit_points` (a spline's through the points), `closed`, `airfoil`, `airfoil_name` (an airfoil file's name line, or null), `tolerance` and `deviation` (mm: the largest distance of a file point from the spline), `warnings`; one undo step named after the file, `Insert naca2412.dat` (`Insert Points` for a text) |
| `points_info` query | `path` | `points` (in the file's order, an airfoil's counts line left out), `name` (the first line when it is not a point), `airfoil`, `layout` (`selig`, `lednicer` or null), `profile_points` (the airfoil's points in the Selig order), `not_airfoil` (why it is none), `x` and `y` ([min, max] of the file's numbers), `closed` (first and last point coincide), `decimals` (the most a number is written with), `warnings` |

`sketch.import_points` (`point_file.rs` and `point_fit.rs` of the sketch
crate) reads coordinates, one point per line:

- A line that starts with two numbers, separated by spaces, tabs, commas
  or semicolons and written with a decimal point (`-.00041`, `61.`,
  `1.5e-3`), is a point. Other lines are skipped: a header, an airfoil's
  name, `#` comments; the first of them ahead of any point is the file's
  name, later ones are counted in a warning. A third value on a line is
  ignored with a warning; a point repeated on the next line is read once.
  A file with fewer than two points is refused in words.
- An airfoil: a file whose x values lie in about 0 to 1 that runs from the
  trailing edge over the upper surface round the leading edge (its
  smallest x) back to the trailing edge (the Selig layout), or whose first
  line of numbers holds the two surfaces' point counts (`61. 61.`),
  followed by the upper and the lower surface each from the leading edge
  to the trailing edge (the Lednicer layout). The counts line is not a
  point; the surfaces are split by the counts (blank lines between them
  are not relied on) and put in the Selig order, the repeated leading-edge
  point dropped.
- The spline: up to 30 points become one spline through every point (a
  Fit Point Spline, `fitted_spline`, closed when `closed`). More are fitted
  by least squares with one cubic spline by control points (`spline` with
  its knots): chord-length parameters, the ends on the first and last
  point, knots added one at a time in the span the points are furthest
  from (between its middle two points), each fit's parameters corrected to
  the points' nearest places on the curve, as long as a point lies farther
  than `tolerance`; at most 60 control points, with a warning naming the
  deviation reached when that cap stops it. A closed list's fit starts and
  ends at its first point with the same tangent. Why not a spline through
  200 points: coordinates rounded to four to six digits put wiggles into
  the curvature of a cubic forced through all of them, which show on an
  extruded surface, and leave 200 points to drag; the fit is smooth, puts
  its knots where the curve turns fastest (an airfoil's leading edge),
  and keeps a few dozen control points to edit.
- An airfoil is always one open spline in the Selig order, its chord along
  the sketch's +X from the leading edge, `chord` long (the file's x extent
  scaled to it), turned clockwise by `angle` about the pivot. A sharp
  trailing edge (both ends within 1e-6 mm) keeps its corner: the spline's
  two ends are one point. A blunt one gets a line between its two ends
  (with `close_trailing_edge`), so the profile is closed and extrudes at
  once. A sketch point marks the leading edge.
- `as: points`: one sketch point per point of the file (an airfoil's in
  the Selig order), nothing else.
- Through MCP the command takes `text` only; `path` is a file read.

### Base features from shapes

An importer that builds bodies itself adds them without files:

- Rust: `Document::add_base_feature(BaseInput { name, source, bodies:
  vec![ImportBody { name, color, shape, face_colors }], operation,
  participants, replaces })` (`core/model/src/exchange.rs`) returns the
  feature and its bodies; `add_base_features(label, …)` adds several as
  one undo step. `face_colors` (mostly empty) gives faces of a new body
  appearances in their colours in the same step ([Colours of STEP and
  IGES files](#colours-of-step-and-iges-files)). The shapes are kernel
  shapes (`SharedPtr<Shape>` with OCCT), stored as B-rep data.
- C++: `Document::add_base_feature(const ShapeList&, json)` with
  `{"name", "source", "operation", "participants", "bodies": [{"name",
  "color"}, …]}` (all optional; `bodies` by shape index). A `color` stays
  in the feature; only imports make appearances of colours.
- `Document::import_f3d(path, json)` imports the bodies of an .f3d/.f3z
  file without history, one base feature per body (`{"history": true}`
  also takes the `.smbh` blobs, `{"owners": true}` bodies of which only
  faces are saved, `{"text": true}` returns a summary instead of JSON;
  the import with the timeline: [.f3d import with the
  timeline](#f3d-import-with-the-timeline)). The file's mesh bodies come
  in after them, one base feature each, placed as the import with the
  timeline places them, with the physical material and appearance their
  records name; the report's `meshes` lists each: `source` (its
  container), `triangles`, `feature` (and `feature_name`, as the bodies
  in `imported`), `bodies`, `appearance` and `material` (the body's ids,
  null where none came in), or `error` for one that could not be read;
  `mesh_gaps` says what of their materials and appearances did not come
  in. The import is one undo step.
  `mitcad::bridge::f3d_bodies` (`core/cpp/bridge/exchange.hpp`, also
  callable from Rust) builds the bodies of an .f3d file into a
  `ShapeList` with their blob, record and build report.

### Coordinates and placements of exports

Every format has the bodies where the design shows them:

- A body is placed by the shown occurrences of its component (each a copy
  in the file), by all of them when none is shown; a body of the root
  once, as it is. Without `bodies`, those of a component that [Remove
  Component](assemblies.md#remove-component-remove_component) took out are
  not written.
- `coordinates: "component"`: each body once, in its own component's
  coordinates.
- `coordinates: {"frame": "CoordinateSystem1"}`: where the design shows
  them, taken into a coordinate system's frame ([Coordinate
  System](construction-measure.md#coordinate_system)).
- `occurrence` (uids `O1/O4` or names `Arm:1/Pin:2`): only the placements
  by this occurrence and the occurrences in it. Listed bodies must be
  placed there (`Pin is not placed in Arm:1`); without `bodies`, the
  bodies it places. A hidden occurrence asked for is written.
- `occurrences` ([Export by occurrences](#export-by-occurrences)): per
  body (uid or name, among those written), the occurrences whose
  placements are written, each a path (`O1/O4`, `Arm:1/Pin:2`, `""` the
  design itself for a body of the root), in every format in the design's
  coordinates (or a coordinate system's frame): a body of a component
  placed twice, one occurrence listed, is one instance in a STEP file (its
  component tree too), one copy in IGES, OBJ, BRep, STL, 3MF and USDZ. An
  empty list, or a body not listed, writes the body as the design shows
  it; a hidden occurrence listed is written. Refused: an occurrence that
  does not place the body (`Part is not placed by Arm:1`), a body not
  written, and with `coordinates: "component"`. Export…'s and File ›
  Export's Selected bodies send the occurrences each body was picked in,
  so that only the picked occurrences are written
  ([Export…](../../../../app/COMMANDS-3.md#the-views-context-menu)).
  `whole` is 3MF's only (`only 3MF files take the occurrences sent
  whole`).
- STL and 3MF: the model triangulates each body (`Kernel::triangle_mesh`
  within `refinement`: vertices shared along the faces' edges, triangles
  facing outwards; a mesh body as it is) and places the mesh. An STL file
  is one solid (named after the file) of every placed copy; binary, or
  text with `ascii`.
  A mesh with a point that is no number, or a placement that is none, is
  refused by the body's name (`Pin cannot be written: its mesh has points
  without a position; hide the body to export the others`).
  An STL file longer than 2,147,483,647 bytes (a binary one of more than
  42.9 million triangles) is written, and `warnings` says its size: many
  readers keep a file's length in a signed 32-bit number, slicers on Windows
  among them, and say that such a file has no geometry (`the STL file is
  2159 MB: …; choose a coarser refinement or export fewer bodies`).
- The kernel's formats: `Kernel::write_file` gets each body with
  `ExportBody::placements` (each occurrence's transform, named by its
  path; none with `coordinates: component`, and a root body's one
  placement moves nothing). The geometry (`geometry/io`,
  `io::Body::placements`) writes them as locations, never changing a
  body's geometry:
  - **STEP:** in the design's coordinates (or a coordinate system's
    frame) a kernel with component trees writes the design's component
    tree ([STEP files of the component
    tree](#step-files-of-the-component-tree)): the file is an assembly
    named after the file whose components are the design's, each written
    once, or the design alone when no occurrence places a body written.
    With `coordinates: component`, and with a kernel that has no
    component trees: when a body moves (a placement that moves it, or
    several), the file is an assembly named after the file, each body a
    part (its name and colour) with an instance per placement, named
    after the occurrence path (`Arm:1/Pin:2`); a root body is an instance
    that does not move. Otherwise the parts alone.
  - **IGES, OBJ, BRep** (and the kernel's STL): a moved copy of the body
    per placement, named after the body with the occurrence path in
    brackets when there are several (`Pin (Arm:1/Pin:2)`). A mesh body is
    moved by its location only (OBJ, BRep).

```json
{"cmd": "export", "path": "assembly.step"}
{"cmd": "export", "path": "local.stl", "bodies": ["Bracket"], "coordinates": "component"}
{"cmd": "export", "path": "pin.igs", "bodies": ["Pin"], "occurrence": "Arm:2"}
{"cmd": "export", "path": "pin.step", "bodies": ["Pin", "Plate"], "occurrences": {"Pin": ["Arm:1/Pin:2"], "Plate": [""]}}
```

Tests: `core.model` (`exchange_tests.rs`: occurrences turned, moved and
copied; an occurrence alone, hidden ones, component coordinates, text
STL, errors), `geometry.io` (`test_placements`: STEP assemblies with
instance names, IGES and OBJ copies, BRep and STL, a mesh body moved),
`cli.exchange` (with OCCT: each format read back where the occurrence
places the body), `tools/ui-import-assembly-test.sh` (the Export dialog's
Coordinates row), `tools/ui-print-test.sh`; `core.model.files-exchange`
(`export_picked_occurrences_4107_tests.rs`: `occurrences` in STEP, its
tree, IGES, OBJ, BRep, STL and 3MF, per body, a hidden one, the
refusals), `cli.export_linked_assembly` (a design linking another that
links a third, each more than once, one turned and one hidden: its 3MF and
STL files read by readers of the test's own, every body at every place
shown, every reference resolved, the STL file's length its facets';
`tools/cli/export-linked-assembly-reported.py`, run by hand, reads those of
a reported assembly of thousands of bodies), `mitcad-model-leaves`' `stl.rs`
(the warning of a file too long).

### Export of the visible bodies

`export` with `"visible": true` and no `bodies` writes only the bodies the
design shows: a body with at least one placement whose body and every
occurrence on its path are shown (the `instances` query's `visible`,
which also leaves out a hidden Bodies folder's bodies); with `occurrence`,
a shown placement within it. In the design's coordinates each body is
written at its shown placements; in the components' coordinates
(`coordinates: component`) once. The hidden bodies are left out, so a
design that keeps hidden alternatives of a body in the same place (an
older version, a body before a cut) gives a file with the shown body
alone; without `visible` every body is written.

```json
{"cmd": "export", "path": "clip.stl", "visible": true}
```

The answer is the `export` answer: `bodies` lists the bodies written. A
3MF file leaves out shown sheet and empty bodies in `skipped`, as it does
for every body (a listed sheet body is refused instead). No body shown is
refused (`there are no visible bodies to export`) and nothing is written.
`visible` with `bodies` is refused (`give the bodies or visible, not
both`), and with `plates` or `plate` too (the print plates write the
bodies they hold: `leave out visible`).

Visible means shown by the eyes and by Isolate: while something is
isolated (`set_isolation`, kept in the design), a placement counts only
when the isolation shows it too (the body isolated at that occurrence
path, or the path inside an isolated occurrence), as the view draws it;
a body isolated at one placement of its component is written at that
placement only. An isolation that leaves nothing shown is refused as
`there are no visible bodies to export`. Without `visible` the isolation
changes nothing: every body is written. The `instances` query with
`"shown": true` lists the same placements (`Document::shown_instances`),
which File › Export counts as Visible bodies and which its web page and
glTF types write.

`"display_state": "Review"` writes the visible bodies as
that Display State shows them, without applying it: its View › Show
kinds, folder eyes, isolation and light bulbs decide, the design's own
display stays as it is and no undo step is made. It stands for
`"visible": true` (giving both is the same), with the same refusals; a
state the design does not have is refused (`there is no display state
Review`). See [Display States in renders and
exports](app-and-agents.md#display-states-in-renders-and-exports).

In a STEP file, AP214 or AP242, `visible` leaves the rest out of the
component tree too ([STEP files of the component
tree](#step-files-of-the-component-tree)): the file has no component,
instance or name of a body that is not shown, but for the components a
shown placement lies in, and a component placed several times is
instanced at its shown placements only. The unit, the coordinates and
the annotations are those of any STEP export of the bodies written.

```json
{"cmd": "export", "path": "body.step", "schema": "ap242", "visible": true}
```

In the application: File › Export's **Visible bodies (n)** for STEP, STL
and 3MF files without plates (`app/COMMANDS-3.md`, "Export: Visible bodies
for STL and 3MF"). Through MCP: `model_export` of an STL or a 3MF
without `bodies`, `plates`, `plate`, `occurrence`, `occurrences` and
`whole` sends `"visible": true` (with `dialect` and `on_bed` too); listed
`bodies` write hidden ones too, `"bodies": []` every body (`docs/mcp.md`).
`model_export` takes `display_state` too, for STEP, IGES, BRep, STL, OBJ,
3MF and USDZ: `{"name": "model_export", "arguments": {"path":
"review.stl", "format": "stl", "display_state": "Review"}}`.
The `export` command itself and `mitcad-cli export` keep writing every
body when none is listed. Code: `ExportPlacement::visible` and `Document::export_bodies`
in `core/model/src/exchange.rs`, the command's `visible` in
`core/model-api/src/exchange.rs`. Tests:
`core/model-tests/files-exchange/src/visible_export_3191_tests.rs` (the
mock kernel: STL and 3MF of three overlapping bodies with two hidden, a
hidden occurrence in both coordinates, nothing shown, the refusals),
`core/model-tests/files-exchange/src/visible_export_isolated_4280_tests.rs`
(a body isolated, an occurrence isolated, nothing isolated, an isolation
of hidden bodies only, the `instances` query's `shown`),
`cli.visible_export_reported` (`tools/cli/visible-export-reported-test.py`:
the reported design from the test files under `MITCAD_MITCAD_REPORTED`,
with the real kernel: the cut bevels the shown body, STL and 3MF of the
visible bodies hold that body alone, All bodies the hidden ones too) and
`cli.visible_step_export` (`tools/cli/visible-step-export-test.py`: STEP
AP214 and AP242 written and read back, with a hidden body, a hidden parent
and one placement of a component placed twice isolated).

### STEP files of the component tree

`export` to STEP in the design's coordinates (or a coordinate system's
frame) keeps the design's components when occurrences place the bodies
written (code: `core/model/src/exchange/step_tree.rs`, the kernel's
`write_step_tree`, the writer `geometry/io` `write_step_tree`):

- The file's top assembly is the design, named after the file. Each
  component that places a body written is written once and instanced by
  each of its occurrences, at the occurrence's placement in its parent
  (as a flexed joint moves it), named after the occurrence (`Pin:2`). The
  design's own bodies are parts placed in the top assembly where the
  design has them.
- The placements written are those of the other formats ([Coordinates and
  placements of exports](#coordinates-and-placements-of-exports)): the
  shown occurrences of a body's component, all of them when none is
  shown, below `occurrence` when one is asked for. Two occurrences of a
  component share their definition when they place the same bodies and
  the same instances at the same placements; otherwise (a joint flexed in
  one) each is written as a component of its own with the component's
  name.
- A component that holds bodies only is a part named after the component:
  its one body (the body's own name goes on its solid, which MitCad's
  import does not read: the body comes back named after the component),
  or its bodies when each is one solid, as the solids of one part, each
  solid named and coloured as its body. Any other component is an
  assembly: its occurrences first, then a part per body, named after the
  body.
- Read back ([STEP assemblies as
  components](#step-assemblies-as-components)), the file gives the same
  tree: the same occurrence paths, one component per definition placed by
  each of its instances, placements within 1e-6 mm, the parts' bodies
  once. Where the two differ: a component's own bodies beside its
  occurrences come back as components of their own (one per body), and a
  component that places one other component once and holds nothing else
  comes back as the part it places (the reader's rule for a body written
  as a compound); a file that places one part once in all reads as its
  bodies.
- A design of its own bodies only (no occurrence places a body written)
  is no assembly: one body, or bodies made of solids and sheets (open
  shells or single faces), one piece each or several, are one top-level
  part holding every solid and sheet directly (no assembly usage), each
  named and coloured as its body with its faces' colours (a face outside
  any shell is written as an open shell holding it); in a coordinate
  system's frame they are moved within that part. The part is named after
  its one body, or else after the file. Bodies that cannot share a part
  are a top-level part each: two bodies of the same name, a body without
  a name other than one solid (read back, the pieces of one name are one
  body, and sheets are split off only when each has a name), or a body
  with edges outside its faces. Read back, the file gives the same
  bodies, the solids closed and the sheets open, a body of several pieces
  one body (the import splits a part into its sheets when each carries a
  name of its own, and makes one body of the sheets of one name and of
  the solids whose item and shell both carry that name, as the export
  names them; a component's part names its solids only, so its solids
  stay a body each).
- With `coordinates: "component"`, and with a kernel that writes no
  component trees, the bodies are written by `Kernel::write_file`: the
  parts alone, or an assembly with an instance per placement when a body
  moves ([Coordinates and placements of
  exports](#coordinates-and-placements-of-exports), STEP).

Tests: `core.model.files-exchange` (`step_export_writes_the_component_tree`:
the tree the kernel gets, a hidden occurrence left out, the formats and
kernels that keep the bodies' placements), `geometry.io`
(`test_step_tree`: a sub-assembly placed twice, a part of two solids and a
body of the design read back with their structure, names, colours and
placements; trees that are refused), `core.exchange`
(`test_step_assembly_import`) and `cli.step_tree_export` with
`cli.step_tree_import` (a design with a sub-assembly placed twice written
and read back into a new design: the same occurrence paths, one component
each, every placed copy where it was). The design's own bodies only:
`geometry.io` (`test_step_tree_design_bodies`: one product without an
assembly usage in AP214 and AP242, in a frame and not, two solids and
one, read back with their names, colours, a face colour and places; a
sheet beside a solid in one product; a body of two solids beside a solid
and alone, two bodies of the same name a product each, a component's part
of two bodies of the same name read back apart;
`test_step_tree_design_sheets`: two solids, an open shell and a single
face as one product in AP214 and AP242, in a frame and not, read back as
two closed and two open bodies with their names, colours, a face colour
and places, the two sheets alone the same; a single solid, a body of two
solids, an open shell and a sheet body of two separate shells as one
product in AP214 and AP242, in a frame and not, read back as four bodies
with their names, colours, face colours and places).

### The same design, the same STEP file

`export` to a STEP file, and every STEP file MitCad writes (the Drawing
Pack's, a component tree's), writes the same design to the same DATA
section every time; only the HEADER's time of writing differs.

- **The colours** of the parts (one presentation per part with a
  coloured body; every part has one, see
  [the body colours of STEP, IGES and OBJ exports](solid-features.md#body-colours-in-step-iges-and-obj-files))
  come in the order of the parts' representations in the file, never in
  an order that depends on where the shapes lie in memory. So a design of
  two or more coloured parts gives the same file from one write to the
  next, and the Drawing Pack's assembly STEP file equals Export's of the
  same design.
- **The assembly's occurrences** (`NEXT_ASSEMBLY_USAGE_OCCURRENCE`) are
  numbered 1, 2, … in each file, in the file's order, also for several
  exports in one session. A program that names an unnamed instance by its
  occurrence's number reads the same names from every export.

Only the order and the numbering are set this way; the contents, the
colours, names, units and structure are what the transfer writes.

Code: `geometry/io/src/step.cpp` (`order_presentations` and
`number_occurrences`, called by `write_document` after the transfer).
Tests: `geometry.step_colour_order` (three coloured parts, two in one
colour, written twelve times from new shapes in one program: the
presentations in the order of their contexts, the occurrences numbered
1 to 3 and every DATA section the same) and `cli.drawing_pack`.

### 3MF

```json
{"cmd": "export", "path": "part.3mf", "bodies": ["Bracket", "F4.b0"],
 "refinement": "high", "colors": {"Bracket": [0.78, 0.16, 0.16]}}
```

`export` with `format` `3mf` (or a `.3mf` path) writes a 3MF file
(`core/3mf`, the core specification, millimetres) for slicers: one build
item, an object named after the file whose components place one mesh
object per body, so slicers load the bodies as the parts of one object in
their relative positions.

- A mesh object is named after its body; a body with a colour refers to a
  base material of that colour, named after it, in one `basematerials`
  group. Faces with appearances of their own colour their triangles
  ([Faces coloured on their own in 3MF
  files](#faces-coloured-on-their-own-in-3mf-files)). A component placed
  twice gives two components of the one mesh object.
- Sheet and empty bodies cannot be printed: listed in `bodies` they are
  an error (`Surface is a sheet body; 3MF takes solids and mesh bodies`);
  when all bodies are written they are left out and listed in `skipped`.
- The result adds `meshes` (per written body, in order: `body`, `name`,
  `triangles`, `volume` of the mesh in mm³, which differs from the body's
  by at most its area times the deviation) and `skipped` (`body`, `name`,
  `reason`).
- Tests: `core.3mf` (writer and reader), `core.model` (`export` with the
  mock kernel), `geometry.io` (`indexed_mesh`: closed meshes facing
  outwards within the deviation's volume), `core.exchange` and
  `cli.export_3mf` (with OCCT).

#### Faces coloured on their own in 3MF files

A body whose faces have appearances of their own (lettering in gold on a
white sign: `set_face_appearance`, or faces an import coloured) is written
to a 3MF file in the colours the view shows: the mesh object refers to
the body's colour (`pid`, `pindex`), and each triangle of such a face
names the face's colour as its own (`<triangle ... pid="1" p1="k"/>`, the
core specification's triangle properties), so that a slicer that reads
colours shows the faces as the design does.

- The colours are base materials of the one `basematerials` group: the
  bodies' colours first (named after the bodies), then one per colour of
  the faces' (to the byte), named `Color #RRGGBB`, in the order the
  triangles first use them. A face whose colour is the body's own (to the
  byte) gives its triangles none.
- The body's colour is the one `export` is given (`colors`, the view's),
  else its appearance's display colour, else the look of a body without
  an appearance: an object whose triangles have properties needs one of
  its own (its other triangles').
- The kernel meshes such a body with each triangle's face
  (`Kernel::triangle_mesh_faces`, the index in the kernel's face order;
  `geometry/io` `indexed_mesh`'s `faces`); a longest edge
  (`refinement`'s `max_edge`) splits a triangle into pieces of its face.
  Bodies without faces of their own colour are meshed by
  `Kernel::triangle_mesh`.
- A slicer's project (`dialect`) carries them alike. A print project of
  the Bambu Studio family and of PrusaSlicer also paints them in
  filaments of their own ([Face colours as filament
  painting](app-and-agents.md#face-colours-as-filament-painting));
  Cura's and a geometry-only file print each body with its one filament
  slot.
- `mitcad_3mf::read` and the 3MF import's reader read the triangles'
  colours back (`Mesh::triangle_colors`; the import makes mesh bodies in
  their parts' colours and does not turn them into face appearances).

Tests: `files::threemf_face_colors_2385_tests` (mock kernel: a white body
with two gold faces and a gold body written and read back, gold on the
faces' triangles as on the gold body, also without the view's colours,
with a longest edge, and faces in the body's own colour adding nothing),
`core.3mf` (`triangle_colors_are_written_as_base_materials_and_read_back`:
the base materials and the triangles' `pid` and `p1`, read back, a part
without a colour of its own refused, a triangle of a colour group left in
its part's colour by the import), `exchange::edges`
(`split_triangles_keep_their_faces`) and `geometry.io`
(`test_indexed_mesh`: each triangle of a box on its face's plane).

### Export by occurrences

A 3MF file of the occurrences chosen: 3D Print sends only the placements
picked, as its STL files do, and puts each one with a print bed face on
its face, also when the body is placed many times turned differently (a
nut in an assembly). `export` takes, in the design's coordinates:

- `occurrences` (every format, see
  [Coordinates and placements of exports](#coordinates-and-placements-of-exports)):
  per body (uid or name, among those written), the occurrences whose
  placements are written, each a path from the root (`O1/O4` or
  `Arm:1/Pin:2`; `""` the design itself, for a body of the root); an
  empty list writes the body's placements as the design shows them (the
  shown ones, all when none is). A body not listed is written as without
  `occurrences`. An occurrence that does not place the body is refused
  (`Body1 is not placed by Nuts:1`). The MCP tool `model_export` passes
  `occurrences` on for 3MF only.
- `whole` (3MF only: `only 3MF files take the occurrences sent whole`):
  occurrences sent whole (a component selected), each a path; the
  placements in each are one object, as they are assembled. A path that
  is the design is refused (`an occurrence sent whole is an occurrence,
  not the design`).

Both are in the design's coordinates; given with an export in other
coordinates they are refused (`the occurrences to write are in the
design's coordinates`).

With `on_bed` the file's objects are:

- each occurrence of `whole` (the outermost one a placement is in): one
  object of the placements in it, put on the bed by the rule of
  [Export on the bed](printing.md#print-bed-faces) (one bed face among
  them turns it, several keep it as assembled);
- the placements `occurrences` picks of bodies with a usable print bed
  face (printed, the face planar and there), outside those: **when there
  are two or more**, each is an object of its own, named `Body1
  (Nuts:1/Nut:2)`, turned onto its face, its lowest point on the bed and
  its middle over the plate's centre; one alone stays with the rest, so
  that bodies printed together (an inlay of another colour) turn with it;
- the rest: the file's own object (named after the file).

The objects turned are set side by side along X, the row centred on the
plate; a row wider than the printer's bed wraps into rows along Y,
centred on the plate too, and objects that still do not fit on the bed
give a warning (`the 10 pieces do not fit on the 256 x 256 mm bed …`;
`… mm with their brims)` when brims widen them); overlaps with an object
kept as designed are left to the slicer's arrange. Neighbours, in a row
and between rows, lie apart by
[the spacing beyond their brims](printing.md#spacing-beyond-the-brims).
Several objects are several build items of the 3MF file
(`mitcad_3mf::Model::objects`), each a components object of the parts'
placements; the Bambu family's `model_settings.config` names each object
with its parts. A file of one object is written as any 3MF export writes
it.

The result's `bed` describes the file's own object (`body`, `face`,
`transform` and `kept` null or empty when it has none: every placement
went apart) and adds `objects`, the others, each `name`, `body`, `face`,
`transform` (rows as `bed`'s) and `kept`, and `on_faces`, how many
placements lie on their print bed faces in all objects (the
application's last line, `3 bodies on their print bed faces`).
`problems` lists each face once.

```json
{"cmd": "export", "path": "nut.3mf", "bodies": ["F2.b0"], "on_bed": true, "occurrences": {"F2.b0": ["O1/O3"]}}
{"cmd": "export", "path": "nuts.3mf", "bodies": ["F2.b0"], "on_bed": true, "occurrences": {"F2.b0": []}}
{"cmd": "export", "path": "assembly.3mf", "bodies": ["F2.b0"], "on_bed": true, "occurrences": {"F2.b0": []}, "whole": ["Nuts:1"]}
```

Code: `core/model-api/src/exchange.rs`, `core/model/src/exchange.rs`.
Tests: `api::print_bed_tests` (a block with its top as the bed face in a
component placed three times turned differently: one occurrence chosen
one object on its top at z = 0; all three three objects side by side;
the component sent whole, and no `occurrences`, keep the assembly; the
refusals), `core.3mf` (several build objects written and read back),
`tools/ui-print-test.sh` (one occurrence selected: one object).

### USDZ

```json
{"cmd": "export", "path": "assembly.usdz", "refinement": "high",
 "design_folder": "/home/me/designs"}
```

`export` with `format` `usdz` (or a `.usdz` path) writes a Universal
Scene Description package (`core/usdz`, the [USDZ
specification](https://openusd.org/release/spec_usdz.html)) for AR
viewers, renderers and other programs that read USD: the bodies as shaded
meshes in the design's component hierarchy, with their appearances.

- **Package:** an uncompressed zip whose files start at multiples of 64
  bytes: first the layer `<file name>.usdc`, then the textures' images
  (`textures/<appearance>.png` or `.jpg`). The layer is binary (the
  `.usdc` crate format, version 0.8.0), which AR viewers require of a
  package's layer; `mitcad-usdz` writes it itself (no USD library).
- **Units and axes:** the points stay millimetres (`metersPerUnit`
  0.001). The layer declares `upAxis` "Y", and its root prim (the
  default prim, an `Xform` named after the file, `kind` component) turns
  MitCad's Z-up a quarter about X (`xformOp:rotateX` -90): Z goes to Y,
  Y to -Z: the design's front (-Y) faces +Z, where Y-up viewers look
  from. Viewers that read `upAxis` and those that assume Y up show the
  design upright.
- **Hierarchy:** each placement of a body is a `Mesh` under an `Xform`
  per occurrence on the way to it (`Arm_1/Pin_1/Body1`), each with its
  placement in its parent (`xformOp:transform`); a root body is a mesh of
  the root prim. With `coordinates: component` each body is one mesh of
  the root prim, as its component has it. `occurrence` keeps the
  placements by that occurrence (its parents' `Xform`s around them). A
  component placed twice is written twice. Prim names are the bodies' and
  occurrences' names made valid (ASCII letters, digits and `_`; `Pin (2)`
  becomes `Pin_2`; repeated names get `_2`, `_3`).
- **Hidden bodies:** without `bodies`, hidden bodies, bodies placed only
  by hidden occurrences and the placements of hidden occurrences are left
  out (`skipped`: `hidden`, `in hidden occurrences only`; empty bodies:
  `an empty body`). Listed bodies are written where they are shown, by
  all their occurrences when none is shown, as the other formats. An
  `occurrence` asked for is written even when it is hidden; hidden ones
  inside it are left out.
- **Meshes** (`Kernel::face_meshes` within `refinement`): each face its
  own vertices with the surface's normals (`normals`, vertex
  interpolation), so edges stay sharp and curved faces smooth; triangles
  counter-clockwise seen from outside, `subdivisionScheme` none, an
  `extent`. A mesh body's triangles are faceted; a sheet body is
  `doubleSided`.
- **Materials:** one `Material` per appearance under `<root>/Materials`
  with a `UsdPreviewSurface`: the base colour (linear), metallic,
  roughness, IOR, clear coat and its roughness, emission (its colour times
  its strength), and opacity times 1 - 0.9 x transmission (the preview
  surface has no transmission: clear glass stays faintly visible). A body
  without an appearance gets its colour from `colors` or its import
  (material `color_rrggbb`), else the default look (`default_look`).
  Faces with appearances of their own are a `GeomSubset` each (family
  `materialBind`, `nonOverlapping`) bound to their material. Specular
  weight is not written.
- **Textures:** an appearance's image (embedded, or its file: an absolute
  path, or relative to `design_folder`) goes into the package, read by a
  `UsdUVTexture` (sRGB, repeated) at the mesh's `st` (face-varying
  texture coordinates): the projection the rendered view uses, planar
  from (x, y), box from the axis each triangle faces most, turned back by
  the rotation and divided by the size of one repeat, in the body's own
  coordinates; with the projection `uv` a mesh body's own texture
  coordinates (its triangulation's UV nodes, which the kernel's
  `face_meshes` gives as `uvs`; USD's `st` runs up the image as MitCad's v
  does), a body without them as box. An image that cannot be read leaves
  the material in its base colour and adds a `warnings` line (`Wood: the
  texture image /path/wood.png cannot be read (...); its base color is
  written`).
- The result adds `materials` (their names, in order: appearance ids,
  `color rrggbb`, `default look`), `skipped` (`body`, `name`, `reason`)
  and `warnings`.
- Checked with OpenUSD's validators (`docs/development.md`, *USDZ
  files*): the package rules (stored, aligned, the file types), stage
  metadata, material bindings and subsets, shader inputs.
- Tests: `core.usdz` (the writer, the compression and a reader that
  checks the package and the layer: alignment, the header and sections,
  prims, points, indices, normals, materials and subsets read back),
  `core.model` (`export` with the mock kernel: the hierarchy, hidden
  bodies and occurrences, appearances, face subsets, texture coordinates,
  textures relative to the design's folder; `gltf_tests`: a mesh's own
  coordinates for `uv`), `geometry.io` (`face_meshes`: face order,
  normals out of the body that agree with the triangles, a mesh body's
  texture coordinates), `core.exchange` and `cli.export_usdz` (with
  OCCT), `tools/ui-import-test.sh` (File > Export's type).

### Animated USDZ

```json
{"cmd": "export", "path": "slider.usdz", "animation": {"fps": 24, "tracks": [
  {"occurrence": "Pin:1", "transforms": [
    [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]],
    [[1, 0, 0, 5], [0, 1, 0, 0], [0, 0, 1, 0]],
    [[1, 0, 0, 10], [0, 1, 0, 0], [0, 0, 1, 0]]]},
  {"body": "Body2", "transforms": [[1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0],
    [0, -1, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0], [-1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1, 0]]}]}}
{"cmd": "export", "path": "study.usdz",
 "animation": {"fps": 30, "study": "Study1", "from": 0, "to": 40, "frames": 41}}
{"cmd": "export", "path": "explode.usdz", "animation": {"fps": 24, "explode": "Explode1"}}
```

`export`'s `animation` (USDZ only;
`core/model/src/exchange/usdz_animation.rs`) writes a mechanism's motion:
the occurrences' `Xform`s and the bodies' meshes get their
`xformOp:transform` sampled along time (`timeSamples`), while the meshes
and materials are written once, as in a still export (no copy per
frame). Without `animation` the file is still.

- **Timing:** `fps` frames per second (positive; the layer's
  `timeCodesPerSecond` and `framesPerSecond`). Frame k is at time code
  `start` + k (`start` 0 by default), or at `times[k]` (increasing; one
  per frame). The layer's `startTimeCode` and `endTimeCode` are the first
  and last frames'. Readers interpolate linearly between samples, matrix
  element by element: exact at the frames, so a large turn wants frames
  close enough together.
- **Poses given** (`tracks`): each track names an `occurrence` (a path
  from the root, `O1/O4` or `Arm:1/Pin:2`) or a `body` (uid or name) and
  its `transforms`, one per frame (every track as many). A transform is
  three or four rows of four numbers, the rotation's rows with the
  translation last (`p' = M p`, as occurrence transforms are; a fourth row
  must be `[0, 0, 0, 1]`), or the same 12 or 16 numbers row by row; a
  rotation and a translation only (no scale or mirror). A matrix with the
  translation in its last row (USD's own, transposed layout) is refused
  with a hint.
  - **Identity:** each occurrence path is its own placement: two
    placements of one component, or a nested occurrence in each of them,
    move independently. A body moves its mesh; a body written by more than
    one placement is refused as ambiguous (`Body1 is written by 2
    placements (Body1:1, Body1:2): animate one of them by its occurrence
    instead`). Targets not given stay where the design has them; a
    child occurrence moves with its moving parent.
  - **`space`:** `parent` (the default): an occurrence's placement in its
    parent occurrence (its own transform's coordinates; the identity is
    its parent's origin), a body's motion in its component's coordinates
    (the identity: where it is). `design`: where the occurrence's
    component, or the body, is in the design at that frame (the identity:
    at the design's origin); each frame is turned into its parent's
    coordinates with the parents' motion at that frame.
- **From a motion study** (`study`, [Motion studies and contact sets](assemblies.md#motion-studies-and-contact-sets)):
  frames from step `from` (default 0) to `to` (default the study's
  `steps`), `frames` of them evenly apart (default one per step, both ends
  included). At each frame the study's keyed joints are driven to their
  values there and solved as `play_study` solves them; contact sets do not
  stop it. The occurrences written whose placement differs from the
  design's at some frame are sampled; a study that moves none of them, or
  whose keyed joint fails at a step, is refused.
- **From an explode view** (`explode`, an explode view's name, of the
  design or of any assembly component; [Exploded views](assemblies.md#exploded-views),
  its *Animated USDZ* paragraph): its steps played from `from` seconds
  (default 0, assembled) to `to` (default the view's end, exploded) at
  `frames` frames (default `fps` per second, both ends included), each
  placement of the view's component moving. `tracks`, `study` and
  `explode` are one of them; `space` is for `tracks` only.
- **Units and axes:** millimetres and the design's Z up, as the still
  export: the root's quarter turn about X (Z up to Y up) turns the samples
  too.
- **The document does not change:** sampling a study evaluates its steps
  apart from the document; its joints, its pose and its undo steps stay.
- **Refused:** `fps` not a positive number; `times` not increasing or not
  one per frame; `start` with `times`; a track with both or neither of
  `occurrence` and `body`, poses not one per frame, a pose that is not
  finite or not a rotation and a translation; an occurrence that does not
  exist or is not written (hidden, outside `occurrence`); the root
  (`""`); a body not written or written more than once; a target given
  twice; `tracks` with `study`, `from`, `to` or `frames`; `space` with
  `study`; another format or `coordinates: component`. More than 100000
  frames or 1000000 samples (frames times moving targets) are refused.
- The result adds `animation`: `fps`, `start`, `end`, `frames` and
  `moved` (the occurrences by path name and the bodies by name, as
  written).
- MCP: `model_export`'s `animation` passes it to `export`, for format
  `usdz` only, with the normal path and `overwrite` rules; its schema
  takes `tracks`, `study` and `explode`.
- Tests: `core.usdz` (the time samples and the layer's time read back,
  the checks), `core.model` (the files tests' `usdz_animation_tests`: a
  slider mechanism's three poses, a component placed twice with a nested
  occurrence moving independently, the design space, a body, a study's
  frames, the refusals, the document's pose and undo steps kept, a still
  export without samples), `cli.export_usdz_animation` (with OCCT);
  OpenUSD reads the samples back with
  `tools/usdz-check/check-animation.py` (`docs/development.md`, *USDZ
  files*).

### URDF

`export` with `"format": "urdf"` (or a `.urdf` path) writes the design's
mechanism as a URDF robot description for ROS 2
(`core/model-commands/src/exchange/urdf.rs`). The MCP tool `model_export` and the
Export dialog (*URDF robot for ROS 2 (\*.urdf)*) take it too.

**Fields:** `path`, `package` (the ROS package's name: lower-case letters,
digits and single underscores, starting with a letter; by default the
file's name made one, `My Arm.urdf` → `my_arm`), `refinement` (as the other
mesh exports), `colors` (body uid or name: sRGB in [0, 1], over the
appearances), `effort` (default 100: N·m on turns, N on slides) and
`velocity` (default 1: rad/s, m/s), the limits URDF requires on `revolute`
and `prismatic` joints. The package is the whole design at the marker:
`bodies`, `coordinates`, `occurrence`, the print bed, slicer and animation
fields are refused, and so are `display_state` and `visible`: hidden
placements are left out without them, and Isolate, which `visible` follows
in the other formats, does not change a package.

**Package:** a folder beside `path` named after the package:

- `urdf/<file name>.urdf`;
- `meshes/<link>_<body>.stl`: binary STL, metres, in the link's frame,
  referred to as `package://<package>/meshes/…`;
- `package.xml` (format 3) and `CMakeLists.txt` (ament_cmake) that install
  `urdf/` and `meshes/`, so the folder builds in a workspace as it is.

Lengths are metres, angles radians, masses kg and inertia kg·m².

**Links:** one per unit of the root component that moves as one: its
top-level occurrences joined by rigid joints (as-built ones too) and rigid
groups. The grounded occurrences and the root's own bodies are the base
link `base_link`, whose frame is the design's origin; with neither, the
first unit is the base, with a warning. Other links are named after their
first occurrence (`Arm:1` → `Arm_1`), made unique and XML-safe. Each other
link's frame is its parent joint's frame at joint value 0, and its
visuals, collisions and inertial are written in it.

- Each shown body of a link is a `visual` and a `collision` with its mesh;
  the visual's `material` is the body's colour (`colors`, its appearance's
  base colour, an imported colour), none without one. Hidden and empty
  bodies are left out (`skipped`).
- The `inertial` combines the bodies' masses, centres and inertia as
  `properties` gives them (parallel axes), turned into the link's frame.
  Bodies without a material use the default material's density, counted
  in one warning. A link without bodies weighs 1e-6 kg (1e-9 kg·m²).

**Joints**, from the root component's joints in effect at the marker
(suppressed ones and those after the marker are not), named after the
joint features. The URDF joint's value is the MitCad joint's value: its
zero is the MitCad joint's zero, its angle, offset and flip folded into
the origins.

| MitCad | URDF |
|---|---|
| `rigid` | none: its sides are one link |
| `revolute` with `rz` limits | `revolute` (`lower`/`upper` from `min`/`max`) |
| `revolute` without limits | `continuous` |
| `slider` | `prismatic` along its slide axis; without limits ±1 m, with a warning |
| `cylindrical`, `pin_slot`, `planar`, `ball` | a chain of single-axis joints in the kind's motion order (`<joint>_tz`, `<joint>_rz`, …) through links `<joint>_1`, `<joint>_2` of 1e-6 kg; `planar` too, as kdl_parser makes URDF's own `planar` fixed |

A turn with one limit only gets half a turn on the other side, a slide 1 m,
each with a warning.

- **Direction:** the tree grows from the base link. A joint whose `a` side
  is nearer the base is written reversed: parent and child swapped, the
  chain in reverse order and each axis negated, so that its value and
  limits stay the MitCad joint's.
- **Tree only:** a joint that would close a loop is left out with a
  warning that names it (the first joints found from the base, breadth
  first in timeline order, are kept); a unit no joint leads to from the
  base is fixed to the base where it is, with a warning. Joints of a
  constraint set and joints inside components are not written (warnings).

**Result:** `path`, `format` (`urdf`), `folder`, `package`, `urdf` (the
file), `links`, `joints` (names, in the file's order), `meshes` (file
names), `bodies` (uids written), `skipped`, `left_out` (`joint`, `name`)
and `warnings` (in words).

With `check_existing: true`, if any planned output already exists, the
command returns `path`, `format` and `existing_files` (their paths) without
writing. The Export dialog uses this to ask before replacing any package
files.

An option of the other formats is refused by its name and nothing is
written: `occurrences`, `whole`, `print_materials`, `bed_face`, `plan`,
`center`, `drop`, `auto_orient` and `spacing` as well as those above.

```json
{"cmd": "export", "path": "/work/arm.urdf", "refinement": "low"}
→ {"format": "urdf", "folder": "/work/arm", "package": "arm",
   "urdf": "/work/arm/urdf/arm.urdf", "links": ["base_link", "Arm_1"],
   "joints": ["Joint1"], "left_out": [], "warnings": []}
```

### Mesh refinement

`export`'s `refinement` (STL, OBJ, 3MF, USDZ, and the meshes of a URDF
package) is a preset or the tolerances themselves:

| Preset | Surface deviation | Angle between facet normals | Triangles a face at most (about) |
|---|---|---|---|
| `low` | 0.1 mm | 30° | 5 000 |
| `medium` (default) | 0.03 mm | 15° | 20 000 |
| `high` | 0.01 mm | 8° | 50 000 |

- A doubly curved face (a sphere's, a torus's, most freeform faces) that
  would get more triangles at the deviation meshes with a larger
  deviation instead, which grows with the face's size: about
  `0.8 × ∫√|K| dA / triangles` (K the Gaussian curvature; 1.1 mm for a
  sphere face of 4.5 m radius at `medium`). A dome of metres so exports
  in about as many triangles as one of centimetres; at an absolute
  0.03 mm a 9 m dome takes 1.5 million triangles and over a minute.
  Faces smaller than about 15 cm (the box's diagonal; a sphere up to
  about 50 mm radius), and planes and extrusions, whose triangle count
  does not grow with their size, mesh at the preset's deviation. Edges
  keep the deviation, so neighbouring faces meet without gaps.
- A cylinder or a cone meshes at most as finely as a turn in
  `triangles / 40` straight pieces (125, 500 and 1 250 for the presets,
  500 in the view; BRepMesh cuts an edge at half its deviation, so a
  circle gets about 1.4 times as many points): where the preset's
  deviation would cut a turn finer (radii over about 0.3 m at `low`,
  1.5 m at `medium`, 3 m at `high`, 0.5 m in the view), the face and the
  edges that bound it mesh with the deviation of such a piece, `R (1 −
  cos(π / pieces))` (2e-5 of the radius for 500), as their triangles are
  mostly their edges' points; an edge takes the smallest such floor of the
  faces it bounds (planes having no say, a doubly curved face its own
  floor, none when a face needs none) and no more than its own curve's,
  so it stays shared by both faces, and a small face beside a large
  cylinder (a bore's wall) meshes as it would without the bound.
- `{"deviation": mm, "angle": radians}` holds the deviation on every
  face, however large: the explicit absolute tolerance. One of the two
  may be left out and is then `medium`'s (`{"deviation": 0.01}` has the
  angle 15°, `{"angle": 0.1}` the deviation 0.03 mm); an object with
  neither is refused with an error that names both fields.
  `face_triangles` added to it bounds the faces as the presets do (`0`,
  the default when numbers are given: no bound). `max_edge` (mm; `0`, the
  default and the presets': none) is the longest edge a triangle of an
  STL, OBJ or 3MF file may have ([Mesh
  files](#mesh-files-in-a-unit-with-a-longest-edge)).
- Edges of a face's different boundaries (an outer edge and a hole's)
  that lie closer together than their straight pieces sag are cut finely
  enough that the pieces do not cross: at a quarter of the curves'
  distance, no finer than 1e-7 mm, so that the face can be triangulated.
  A plane ring 0.18 µm wide, left where a cone joined to a cut sphere is
  that much smaller than the cut circle, gets edges of about a thousand
  points where the deviation alone gives fifty; edges that touch keep
  their deviation. Two edges of the same boundary that pass that close
  without touching are cut alike, so a plane whose outer boundary comes
  back within less than the High deviation of itself is triangulated at
  High. Every mesh (export, the view, `face_meshes`) does so.
- A freeform face's triangles are measured against its surface once the
  mesher is done with it, in every mesh (the exports, the view): where some
  of the surface lies more than twice the face's deviation from them, they
  are split onto it at that deviation, the points on the face's edges as they
  were (`OnSurfaceAlgo` in `geometry/io/src/mesh.cpp`). OCCT's
  mesher can leave triangles straight across such a face: a pipe of 2.6 mm
  along a Projected Curve came out pinched at `medium`, 1.2 mm off, and right
  at `low` and `high`. Faces that hold are left as the mesher made them. The
  splitting stops at about four times the preset's triangles a face, in the
  view at the bound, past which the face takes a larger deviation. Flex
  items' bodies, meshed by their section, are not measured.
- A face that still cannot be triangulated fails the export. A person
  reads its surface's kind, `Body1: a face could not be triangulated (its
  surface: cylinder)`, the face being the error's place; the agents'
  detail (the CLI's and MCP's error, the log) keeps its topological name,
  `Body1: a face could not be triangulated: F1:side0 (cylinder)` (its
  index among the body's faces, `face 2`, when it has no name).
- The view alone draws a face that is not a plane and that cannot be
  triangulated as asked more coarsely (up to three attempts, each at twice
  the deviation and wider angles up to 30°) rather than leave a hole. The
  exports and the measurements of surfaces (curvature) never do: they fail
  as above. The web page and glTF, which mesh such a face coarser, say so
  in a warning (`a face could not be meshed exactly`), with its names in
  the log.
- `mitcad-cli export --refinement low|medium|high` takes a preset,
  `--deviation MM --angle DEG` the absolute tolerance. MCP's
  `model_export` takes `refinement` as `export` does, a preset or the
  object (`docs/mcp.md`), e.g. `{"name": "model_export", "arguments":
  {"path": "wheel.stl", "format": "stl", "refinement": {"deviation":
  0.03, "angle": 0.052}}}` for a small printed part, and replaces an
  existing file only with `"overwrite": true`.
- The 3D view meshes with the same algorithm, at a deviation by each
  body's size (a thousandth of its box's diagonal, from 0.01 to 0.5 mm),
  12° on edges and 15° inside faces, every face that is not a plane held
  within 20 000 triangles (`app/view/ViewTessellation.hpp`; the export
  presets above do not depend on it), on the model's worker thread after
  each job, all the bodies of the job together so that their faces are
  meshed in parallel on every core (`mesh_all_in_place`;
  [architecture](../../../../docs/architecture.md), Application).

Tests: `geometry.io` (`test_building_scale_sphere`: a 9 m dome's sphere
faces within the bound, its STL a few megabytes, a 9 cm dome meshed as
without the bound, meshing in place kept; `test_mesh_all_in_place`:
bodies meshed together as one by one, shared faces, kept meshes, cancel;
`test_building_scale_round_faces`: a tank's and a cone's floors, the
tank's counts with and without the bound;
`test_building_scale_cone_faces`: the cone's counts with and without it,
at 0.02 mm (at 0.01 mm the cone without the bound takes about 3.7 GB);
`test_building_scale_small_faces`: a can and a small bore through the
tank meshed as without it; `test_building_scale_meshed_in_place`: meshing
in place kept, one shape at a time (the four each a group of their own);
`test_shape_deviation`: the deviation by size and its steps, a moved
copy's the same, bodies of three sizes meshed together as alone and kept;
`test_held_face_triangles`: a wavy B-spline sheet over the bound held
within it, a sphere and fillets within a bound of 2 000 and a torus fewer
than without it, kept when meshed again; `test_close_wires`: a cut sphere
joined to a cone 0.18 µm inside its cut circle, turned and not, closed at
every preset; `test_untriangulated_face_named`; `test_deviation_held`: a
surface left by its triangles found and held, one covered beside its
parameters not; `test_pinched_tube_held`: a tube that the mesher leaves
pinched shut, meshed whole at every preset and for the view),
`cli.pipe_projected_curve_mesh` (that pipe at every preset and in the view), `core.exchange`
(`test_mesh_on_bed`: that body, turned and not, as STL in place and on
the print bed and as a print plate's 3MF, closed, no triangle without an
area, the same triangles and volume; `test_untriangulated_face_named`:
the face's name in the export's error), `core.model` (`exchange_tests`:
the presets' tolerances), `app.view_tessellation` (the view's meshes of
the dome, also meshed with another body) and
[tools/ui-large-mesh-test.sh](../../../../tools/ui-large-mesh-test.sh).

### Mesh files in a unit with a longest edge

The application's Save as Mesh (a body's or a component's context menu,
[user guide](../../../../docs/user-guide/import-and-export.md#save-as-mesh)) writes STL, OBJ
and 3MF files with `export`; these are its options:

```json
{"cmd": "export", "path": "Bracket.3mf", "bodies": ["F2.b0"], "unit": "in",
 "refinement": {"deviation": 0.03, "angle": 0.26, "max_edge": 2}, "on_bed": true}
```

- **`unit`**: the numbers of the file in that unit, the bodies keeping
  their size: STL's vertices; a 3MF model's `unit` attribute (`inch`,
  `centimeter`, …) with its meshes and the placements' moves in it (the
  result's `meshes` volumes stay in mm³); OBJ by the kernel's writer
  (`geometry/io` `ObjWriteOptions::unit`). BRep and USDZ ignore it.
- **`max_edge`**: the model splits every edge longer than it at its
  middle after the kernel's meshing, round by round until none is longer
  (`core/model-leaves/src/exchange/edges.rs`): a triangle with one long edge
  becomes two, with two three, with three four, an edge split alike in
  both of its triangles. The new points lie on the triangles, so the mesh
  keeps its shape, deviation and volume, stays closed and faces outwards;
  only triangles are added. A body that would get more than 20 000 000
  triangles is refused (`Body1: the maximum edge length 0.001 mm would
  make more than 20000000 triangles`), and so is a negative length. OBJ
  with a longest edge (or on the bed) writes the model's meshes as mesh
  bodies (`Kernel::triangle_body`); without either, the kernel's OBJ
  writer meshes the bodies itself.
- **`on_bed`** takes OBJ too: the bodies' placements turned and moved as
  for STL ([Print bed faces](printing.md#print-bed-faces)).
- **A file per body** is an `export` of each body alone (its `bodies` one
  uid, with the `occurrence` it was chosen in): each file one piece, so
  each body lies on its own print bed face.

Tests: `api::mesh_export_tests` (STL, 3MF and OBJ in a unit; a longest
edge in STL, 3MF and OBJ, kept shape and volume, refused; OBJ on the bed;
a file per body each on its own face), `exchange::edges` (splitting a box
and a sliver, too many triangles), `core.3mf` (a model in inches read back
in millimetres), `geometry.io` (`test_obj`: an OBJ file in centimetres),
`app.unit` (`save_as_mesh.cpp`), `tools/ui-save-as-mesh-test.sh` and
`tools/ui-windows-save-as-mesh-test.ps1`.

### DXF exports

Every DXF export writes through `mitcad_dxf::write_string`:
`export_sketch`, `export_flat_pattern_dxf`, `export_face_dxf`,
`export_cut_sheet` and `export_drawing` as DXF. They share the file's
length unit and the R2000 content strict readers expect; a sketch's file
also chooses its construction geometry and its points.

#### The length unit of DXF files

Every DXF export writes its coordinates in the design's length unit
(`set_units`) unless it names another in `units`. `units` takes the units
`set_units` reads (`mm`, `cm`, `m`, `in`, `ft`, `um`, `km`, `yd`, `mi`,
`mil`); an unknown one is refused. The header names the unit: `$INSUNITS`
its code (inches 1, millimetres 4, centimetres 5, …) and `$MEASUREMENT`
0 for the imperial units, 1 for the metric ones. So an inch design's
files are in inches (`$INSUNITS` 1, `$MEASUREMENT` 0) and a millimetre
design's in millimetres. The file holds the same geometry in either unit:
its coordinates, radii and text heights are the millimetres divided by
the unit's length (25.4 for inches). A drawing's DXF is the sheet in that
unit of paper: an A3 sheet in inches is 16.54 x 11.69, and a 1:1 view
measures the model in inches; its texts scale with it, and line widths
are not written (each pen is a layer). `sketch.import_dxf` and `dxf_info`
read the unit back from `$INSUNITS`, so a MitCad DXF comes back at its
size in a design of any unit. Each command's result names the unit
written (`units`; `export_drawing`: `file_units`, as its `units` is the
unit of the values).

Only the numbers and the header change with the unit: a sketch's file in
millimetres and in inches holds the same entities on the same layers with
the same line types (test
`an_inch_design_s_sketch_comes_back_at_its_size_through_the_dxf_reader`). A
program that does not read `$INSUNITS` and asks for the unit instead reads
the numbers in the unit chosen there: a millimetre file opened as inches
comes in 25.4 times larger than the design, an inch file opened as
millimetres 25.4 times smaller. A file opened in its own unit is the
design's real size, so geometry that is too small for a tool (a slot
narrower than the cut, a hole smaller than the kerf) is too small in the
file as well.

#### DXF R2000 files for strict readers

An R2000 file carries, besides the geometry, the groups that the DXF
reference lists and that a strict reader expects at their place (without
them such a reader refuses the file with a bad group sequence):

- the dimension style table's own subclass with its group 71 (`0`: no
  handles follow), and the standard dimension style's text style
  (DIMTXSTY, group 340, the `Standard` text style);
- a plot style on each layer (group 390 after the line weight): the
  `Normal` entry of the `ACAD_PLOTSTYLENAME` dictionary, a dictionary with
  a default (`ACDBDICTIONARYWDFLT`, handle E) whose entry is a
  placeholder (`ACDBPLACEHOLDER`, handle F), both declared in the CLASSES
  section; the root dictionary names it beside `ACAD_GROUP`, and the
  dictionaries' entries carry their reactor group;
- arc angles in [0, 360) degrees (an end angle of 450 is the same arc, but
  not a value the reference program writes).

Not written, as the reference's minimal R2000 content does not need them:
layouts (LAYOUT objects, `ACAD_LAYOUT`, the block records' group 340)
and an `*Active` viewport; readers make their own. R12 files are written
without the R2000 additions.

`mitcad_dxf::check_r2000` checks written R2000 text on its own, without
the reader or the writer: the sections and the nine tables in their order
with their required entries; each record's groups in the reference's
order (subclass markers included) for every record kind MitCad writes, a
kind it does not know being refused; the value types of the groups;
unique handles below `$HANDSEED`; owners and pointers that name an
existing record of the right kind; layers and line types that exist; a
class for each object of a class. It returns the problems, each with its
line.

Tested by `core/dxf/tests/files/r2000_check.rs` (a Flat Pattern of a plate
with a slotted edge whose tongues end in half circles across angle zero,
holes and bend lines, passes the check and reads back, also as R12; every
entity and table entry the writer makes passes; a file with any of the
four faults above is refused and the same drawing as written passes; the
check refuses a missing group, two swapped groups, a pointer to nothing
or to the wrong kind, a missing class, a handle over `$HANDSEED`, a value
of the wrong type, a table out of order and an R12 file) and
`core/model/src/sheet/flat_dxf_tests.rs`
(`every_process_writes_a_file_strict_readers_take`: the Flat Pattern
drawing of each process, bend direction and unit passes the check).

#### Construction geometry in a sketch's DXF

`export_sketch` writes the curves a cutting program is to cut: the
sketch's curves on the layer `0`. Its construction curves and center
lines (lines with `centerline`, which are not cut either) are left out
unless the command has `"construction": true`; then they are written too,
on the layer `construction`. The lines that stand for the sketch's axes
are never written. The result's `construction` says which was done:

```json
{"cmd": "export_sketch", "sketch": "Sketch1", "path": "plate.dxf", "construction": true}
```

The Export dialog's **Include construction geometry** (off unless chosen,
remembered as `export/dxfConstruction`), the CLI's `export-sketch
--construction` and MCP `model_export`'s `construction` (with `sketch`)
set it; the sketch's context-menu Export DXF opens the Export dialog on
that sketch, with the same check.

#### Points in a sketch's DXF

`export_sketch` also writes the sketch's free-standing points, the
points no curve refers to (not a line's end, an arc's or circle's centre
or a spline's control point), as POINT entities on the layer `POINTS`:
marks a cutting table or a drill takes as hole positions. Each is where
the sketch solved it, in sketch coordinates and in the file's unit.
Construction points are written only with `construction` too, on the
layer `construction`; the sketch's origin point and the ends of its axes
are never written. `"points": false` leaves every point out; the result's
`points` says which was done:

```json
{"cmd": "export_sketch", "sketch": "Sketch1", "path": "plate.dxf", "points": false}
```

`entities` counts the points written. Insert DXF (`sketch.import_dxf`)
reads the POINT entities back as sketch points, so a sketch's points come
back in another sketch. The Export dialog's **Include points** (on unless
unchecked, remembered as `export/dxfPoints`), the CLI's `export-sketch
--no-points` and MCP `model_export`'s `points` (with `sketch`) set it.

### Export Face as DXF

The Make tab's Export Face as DXF (also a face's right-click menu) writes
one body's outline for a laser, waterjet or plasma cutter, without a cut
sheet (`core/model-api/src/cut_sheets.rs`):

```json
{"cmd": "export_face_dxf", "body": "F2.b0", "face": "F2:top",
 "occurrence": "O1", "path": "plate.dxf", "units": "in"}
```

Fields: `body`, `face`, `occurrence` (the occurrence that places the
body, uids or names; wherever it is shown when left out), `path`,
`units` (the design's length unit when left out, see
[DXF exports](#dxf-exports)), `outline` (`body`, the default: the body's
outline seen along the face; `face`: the face alone, [A face's own
outline](#a-faces-own-outline); another value is refused; for a
cylindrical or conical face both mean the face laid flat), `label` (a
text written in the middle of the outline on the layer `LABEL`; left out:
none). Nothing is
added to the design and nothing is an undo step (class file IO). The
answer: `path`, `body`, `name` (the body's), `face`, `outer` and `inner`
(the loops written), `width` and `height` (the outline's box, mm),
`units` (the unit written), `laid_flat` (true for a cylindrical or
conical face laid flat, false for a planar face) and `outline` (`face`
for the face alone and for a face laid flat, `body` for the body's
outline).

A planar face: the body is seen square on to `face` from outside, in its
occurrence, and its outline is worked out as a
[cut sheet](manufacturing.md#cut-sheets)'s part has it: the silhouette
of the projection along the face's normal (`face_plane` gives the face a
plane). A cylindrical or conical face is laid flat at its own size
instead (below). Either way the file has the outer loops on the layer
`CUT_OUTER` and the holes on `CUT_INNER`, at 1:1 with the lower left
corner of the outline's box at the origin, in `units`. A face the body
does not have, or a body that is gone, is refused with the reason
(`F7:top is no planar face of Body1`).

#### The outline's material probes

The outline's material probes are segments along the face's normal 1 µm
beside each loop (`Kernel::segments_crossings`). They take each face's
box from its surface and its edges' curves, not from a display mesh (a
mesh's box ends at its nodes, up to the display deflection inside a
circular rim). So the window, which meshes its bodies for display, writes
the same outline as `mitcad-cli`, which makes no display meshes: a
ring's top is its outer circle on `CUT_OUTER` and its hole on
`CUT_INNER` in both.

#### A face's own outline

With `"outline": "face"` a planar face is written alone, not as the
body's silhouette along it (a cube's triangular corner face is its
triangle):

```json
{"cmd": "export_face_dxf", "body": "F2.b0", "face": "F3:vertex(V{…})",
 "outline": "face", "path": "corner.dxf", "units": "mm"}
```

- The face's boundary as `Kernel::face_boundary` gives it (every piece of
  a split face, without the edges between them; its holes too), moved
  where its occurrence places the body (`occurrence`, as for the body's
  outline; a rotated one moves it), seen along the face's normal from
  outside in the frame the body's outline has (the x axis along
  z × normal, else x), joined end to end into closed loops (ends within
  1 µm, more on a face over a metre across, are one corner;
  `core/model-drawing/src/face_outline.rs`).
- A loop inside an even number of the others is an exterior, written on
  `CUT_OUTER`, the others holes on `CUT_INNER`, at 1:1 in `units`, the
  lower left corner of the box at the origin, as the body's outline is.
  Lines stay lines, circles and their arcs arcs (a mirrored placement
  turns them the other way); an ellipse is written as the rational
  B-spline it is, a B-spline edge as its B-spline.
- Refused in words before anything is written, the face its place: a
  face the body does not have (`The face is no longer on its body.`), a
  face that is not flat, a face whose edges cannot be read, and a
  boundary that is not closed loops (`This face cannot be written alone:
  its edges do not close into loops.`, also `it has no edges` and an
  edge that is a helix or a curve that cannot be written). The detail
  names the face and the body.

The application's panel:
[app/COMMANDS.md](../../../../app/COMMANDS.md#export-face-as-dxf-the-outline-choice-mitcad5281).

#### Cylindrical and conical faces laid flat

A cylindrical or conical face (stored so, or as a spline within 1e-6 mm
of one; also an oblique cone, straight lines from one apex over a
circle) is laid flat at its own surface and written at its own size,
with no material allowance:

```json
{"cmd": "export_face_dxf", "body": "F1.b0", "face": "F1:side0", "path": "tube.dxf"}
```

- **The development** is the kernel's `face_development`
  (`core/model-base/src/kernel.rs`): the chart of
  `sheet_face_development` (Convert to Sheet Metal's) with the neutral
  surface on the face itself. A cylinder's face lies flat as `(angle
  round the axis × radius, length along the axis)`, a cone's as the
  development about its own apex (its circles arcs about the apex as long
  as they are, its straight lines lines from the apex). A cone's face
  that reaches its apex is laid flat too (the apex at the sector's
  centre); one that meets the apex more than once is refused. Edges along
  the straight lines and round the axis are lines and arcs from their
  exact ends; other edges are B-splines through their exact development
  within 1e-8 mm, written to the file as those B-splines.
- **The seam:** a face that runs all the way round its axis opens at its
  own seam (where the face's angle round the axis is least; the same
  place on every export), with no Corner Gap; a hole across the seam is a
  notch at each end of the outline.
- **Seen from outside the body:** the outline shows the face as seen
  from the side its outward normal points to (a cylinder's chart turned
  over for a bore, a cone's for an outer face), turned over again where
  the occurrence mirrors the body (`developed_face_regions`,
  `core/model-commands/src/sheet/developed_face.rs`).
- **The file** is the planar face's (`developed_part_view`,
  `core/model-drawing/src/developed_face.rs`).
- **Refused before anything is written**, in words: a face curved two
  ways (its Gaussian curvature times its size squared above 1e-6, by
  `face_bending`: "The face is curved two ways, as a sphere or a torus
  is, so it cannot be laid flat without stretching: …"), and a face the
  development cannot follow ("The face cannot be laid flat: <why>. …").
  Each refusal has the face (with its body) as its place and the face's
  name and the kernel's reason as its detail (`notice::placed`), so the
  application's message paints the face on hover.

Convert to Sheet Metal of the same face, then Export Flat Pattern, is the
rolled sheet's blank at its neutral surface with its Corner Gap; the
face's own size is this command's.

#### The folds of a flattened body

A planar face of a body that a [flatten](sweeps-surfaces.md#flatten) made,
written with `outline` `body`, is the net's outline with its
folds as bend lines on the Flat Pattern's layers: `BEND_UP` where the
source's faces rise towards the side the file shows, `BEND_DOWN` where they
fall away from it. The side is the one the face's outward normal points to,
so a net turned over by Reverse Normal has its folds the other way. Faces
that go on smoothly into each other have no fold line. The answer has
`"bends": {"up": n, "down": n}` when there are any. Copies of the net, and
a moved one, keep their folds (`Document::flat_folds`,
`core/model-commands/src/document/flatten.rs`). `outline` `face` writes the one face
without fold lines. Test: `cli.flatten_net`.

#### Tests of Export Face as DXF

- Planar faces: `a_face_s_outline_is_written_at_full_size_from_the_origin`
  (`core/model-tests/drawing/src/face_dxf_tests.rs`, mock kernel); the
  unit: `core/model-tests/drawing/src/dxf_units_tests.rs`.
- A ring's top (its outer circle on `CUT_OUTER`, its hole on
  `CUT_INNER`):
  ctest `cli.face_dxf_ring`
  (`tools/cli/face-dxf-ring-test.py`, OCCT: the circles of 100 and 90 mm
  on one centre and the ring between them extruded, written in a live
  document after the disc was extruded first, with and without `units`,
  in a moved occurrence with and without `occurrence`, read again and by
  `mitcad-cli pack`, and a cut sheet of the rings); the window's case,
  the ring's top exported after the window has shown it:
  `tools/ui-export-face-panel-test.sh`.
- Faces laid flat: `core/model-commands/src/sheet/developed_face_tests.rs` (a
  cylinder strip, a full wrap 2πR wide with a hole across its seam, a
  cone frustum's sector with its arcs 60π and 120π long, curves turned
  over), `core/model-drawing/src/developed_face_tests.rs` (the outline's
  loops, orientation and B-spline edges),
  `core/model-tests/drawing/src/face_dxf_curved_4131_tests.rs` (the
  command on the mock kernel: the files, repeat exports equal, refusals
  with nothing written), `geometry.face_development`
  (`geometry/tests/test_face_development.cpp`: the kernel's development
  of real cylinders and cones: a half strip across the seam, a full
  wrap, a hole across the seam, a frustum, cones to their apex, a sphere
  refused).
- A face's own outline: `core/model-drawing/src/face_outline_tests.rs`
  (edges in any order and direction joined, exteriors and holes, an
  island in a hole, a tilted face, a rotated and a mirrored placement, an
  ellipse and a B-spline, open edges refused),
  `core/model-tests/drawing/src/face_dxf_outline_5281_tests.rs` (mock
  kernel: a top with a rounded corner and a hole and a side parallel to
  z, each written both ways and read back; a turned occurrence; the
  design unchanged; refusals) and ctest `cli.face_dxf_outline`
  (`tools/cli/face-dxf-outline-test.py`, OCCT: a cube's and a block's
  corner triangles alone and the bodies' silhouettes along them, the
  block's side parallel to z both ways, a ring's top with its hole, a
  turned occurrence, a triangle in inches).

### Export Drawing Pack

The deliverables of several designs of a project written into one folder
in one run (File › Project › Export Drawing Pack…, `mitcad-cli pack`).
Not document commands: three functions of `mitcad_model_api`
(`core/model-api/src/pack.rs`), JSON in and out, which the bridge gives
the application and the CLI (`Document::pack_items`,
`Document::export_pack_items`, `pack_file_names`). The application reads
each design without a window, as its saved file (`load_design`, its
links followed by `update_links`) or a saved version (`load_version`),
recomputes it, and keeps that reading for the whole pack
(`app/files/DrawingPack.cpp`).

#### What a design offers a pack: pack_items

**`pack_items`** (`{"name": "<the design file's name>"}`), on a computed
design: what it offers a pack. The answer has `name`, `stem`,
`part_number` (the root's `Part number` property, or null), `units` (the
design's length unit, the DXF files') and `rows`: the design's first,
then each component that places bodies or has drawings, then each body.
A row has `row` (`design`, `component`, `body`), `name`, `stem`,
`part_number`, `component` (a component row's uid; a body's component),
`body` (a body row's uid) and its items:

| Field | Items |
|---|---|
| `step`, `3mf` | an item (`{"kind": "step", "bodies": [...], "stem"}`), or null: the design's has no `bodies` (all of them, as File › Export…'s All bodies), a component's the bodies it places (its own and those of the components placed in it, without a [reference wing](solid-features.md#wing-structure-ribs-and-spars), which the item's `left_out` lists), a body's itself |
| `drawings` | the drawings of the design (all) or of the component (its own), each `{"kind": "drawing", "drawing", "name", "stem"}`; cut sheets are not offered; a body row has none |
| `flat_patterns` | the sheet-metal bodies of the row with a Flat Pattern that is valid (or none yet, which its export makes with a new item's settings), each `{"kind": "flat_dxf", "body", "name", "stem"}` |
| `face_stem` | a body row's: the stem of its faces' DXF files (`<stem> face`) |
| `faces` | a body row's planar faces, each face the kernel names and gives a plane of (as `export_face_dxf` takes it), the largest first (equal areas by name): `{"kind": "face_dxf", "body", "face", "name" (the body's), "index" (from 1 in that order), "area" (mm²), "stem"}`, the stem `<face_stem> <index>` (`face_stem` alone for a body's only planar face). So a design read without a window offers its faces as the one open in a window does |
| `notes` | why a kind is not offered, in words: `step` (`the design has no bodies`, `the component places no bodies`, `the component places only the wing that a wing structure is made in`), `drawings` (`the design has no drawings`, `the component has no drawings`, `drawings belong to the design or a component`), `flat_patterns` (`the design has no sheet-metal body`, `the component places no sheet-metal body`, `the body is not sheet metal`, `the Flat Pattern of Bracket is not valid`), a body's `faces` (`the body has no planar face`) |

A stem is what the item's files are named after: the design's or a
component's `Part number`, else its name (the design's file name); a body
or a drawing alone in its component takes the component's stem, one of
several adds its own name (`BR-100 Body2`, `BR-100 Drawing2`).

#### Writing a design's pack items: export_pack_items

**`export_pack_items`**: writes items of one design. The request:
`items` (each with `kind`, `path`, the fields of its kind and `replace`),
`title` (the design's file name: a drawing's title where it has none, as
its single export gives it), `colors` (the 3MF parts' colours by body
uid, the view's, as File › Export… gives them; filtered to the item's
bodies), `schema` (STEP, `ap214` default), `unit` (STEP, `mm` default),
`refinement` (3MF, `medium` default), `units` (DXF; the design's when
left out), `folds` (a Flat Pattern laid flat by triangulation: its fold
lines too; default false). Each item runs the command its single export
runs:

| `kind` | Command |
|---|---|
| `step` | `export` with `format: step`, `schema`, `unit` and the item's `bodies` |
| `3mf` | `export` with `format: 3mf`, `refinement`, `colors` and `bodies` |
| `drawing` | `export_drawing` of the kept `drawing` as `pdf` with `title` |
| `face_dxf` | `export_face_dxf` of `body`, `face` and `occurrence`, in `units` |
| `flat_dxf` | `export_flat_pattern_dxf` of `body` with `folds`, in `units` |

A file already at the item's path is left as it is (`kept.pdf is already
in the folder; it was left as it is`) unless the item has `replace`. An
item that fails is that item's `error` (the refusal as the application
reads it, its names in the detail) and the others are still written. The
answer: `items` (each `kind`, `path`, `written`, and `result`, the
command's answer with the item's `left_out`, or `error`), `written`,
`failed`. Nothing is added to
the design and nothing is an undo step; a request that is not one is
refused.

#### The pack's file names: pack_file_names

**`pack_file_names`**: `prefix`, `stamp`, `separator` (default `_`),
`existing` (the names of the files in the folder) and `files` (each
`stem`, `extension`, `resolution`, `include`, default true). A file's
name is the prefix, the stamp and the stem, each left out when empty,
joined by the separator, with its extension; `<>:"/\|?*` and control
characters become `-`, spaces at the ends and dots at the end go, an
empty stem is `Unnamed`, and a Windows device name (`CON`, `COM1`, …)
gets `_`. A name is taken when an earlier file of the pack has it
(`duplicate`) or the folder has it (`exists`), compared without regard
to case; the file's `resolution` then decides: `number` (the first free
`<name> (2)`), `skip`, `replace` (a file in the folder only); none, or
one that does not apply, leaves it unresolved and not written. The
answer: `files` (each `name`, `conflict`, `resolution`, `write`),
`unresolved`, `count` (the files written).

#### The pack from the command line: mitcad-cli pack

`mitcad-cli pack <plan.json> [--json]` reads a plan: `project`,
`folder`, `prefix`, `stamp`, `schema`, `refinement`, `taken` (the
resolution of every taken name; left out, taken names are listed and
nothing is written) and `designs` (each `path`, `version`, `picks`:
`{"row": "design" | <component uid> | <body uid>, "items": ["step",
"3mf", "drawings", "faces", "flat_patterns"]}`, and `faces`: `{"body",
"face", "occurrence"}`). It prints a line per file (`Written`, `Failed`
with the reason, `Skipped`) and per kind asked of a row that does not
offer it (`Unavailable` with its note); exit status 1 when a design
cannot be read or a file fails.

#### Tests of the Drawing Pack

Tests: `pack.rs`'s own (the names, taken names and their choices),
`core/model-tests/files-exchange/src/drawing_pack_3493_tests.rs` (mock
kernel: a design's rows and stems; STEP, 3MF, drawing PDF and face DXF
written by their commands, a failure partway through, a file in the
folder left as it is, nothing added to the design),
`drawing_pack_3531_tests.rs` (a body's planar faces the largest first, a
body without one, a face of each of two designs written by the pack
equal to `export_face_dxf`'s file), ctest `cli.drawing_pack`
(`tools/cli/drawing-pack-test.py`, OCCT: a project of a part, a
sheet-metal part and an assembly, a version read, taken names, the files
equal to the single exports', a second run that writes nothing over);
the dialog: [app/COMMANDS.md](../../../../app/COMMANDS.md), "Export
Drawing Pack".

### Saving an assembly as a single body

Save as Single Body (`document/single_body.rs`) writes the solids that
the design or one of its occurrences shows as a design file of its own
whose root holds one body. This design does not change.

| Command | Fields | Result |
|---|---|---|
| `save_as_single_body` | `occurrence` (the occurrence path from the root, uids `O1/O4` or names `Arm:1/Pin:2`; empty or left out: the root), `path` (the design file to write), `name` (the body's name; left out: the design's root name, or the occurrence's component's name) | `path` (absolute), `occurrence`, `name`, `solids`, `surfaces`, `meshes`, `left_out` (below) |

| Query | Fields | Result |
|---|---|---|
| `save_as_single_body` | `occurrence` (as the command's) | `name`, `solids`, `surfaces`, `meshes`, `left_out`, `blocked` (why nothing can be saved, or null) |

- **What goes in.** Every visible solid body of the occurrence and of the
  components inside it (`Document::instances`: its light bulb, its
  occurrences' and its component's Bodies folder shown), but a
  [reference wing](solid-features.md#wing-structure-ribs-and-spars)
  where anything else is shown, placed as it is shown: the evaluated placements at the timeline marker, which hold the
  joints' pose (a step of a motion study kept by `play_study`, a
  `drive_joint`) and flexible occurrences as they flex. A component
  placed more than once gives one solid for each placement. `solids`
  counts the bodies taken, a body placed twice twice.
- **One body, not joined.** The placed solids are put together as they
  are (`Kernel::compound`), not united: holes, clearances and solids that
  do not touch keep their exact geometry, and the body holds several
  solids where they are apart. The body is the single body of one base
  feature (`source`: the source design's root name and the occurrence's
  path name, a label only), named `name`.
- **Its coordinates.** The occurrence's origin and axes as it is placed
  at the time of saving (`Document::path_transform`); the design's for
  the root.
- **Left out.** Surface and mesh bodies (counted in `surfaces` and
  `meshes`) and the reference wing. `left_out` lists each body once with
  `body`, `name` and `reason` (`only solid bodies go into the single
  body`, or the wing's), a wing's row as an
  [export's](solid-features.md#wing-structure-ribs-and-spars);
  null when nothing is. Nothing else of
  the source goes with the body: no components or occurrences, joints,
  motion studies, contact sets, features, sketches, parameters or links
  back to the source, so that the new design is a snapshot that changes
  of the source do not reach. The units are the source's.
- **Refused.** An occurrence path that is not in the design (`no
  occurrence path …`, or `the chosen occurrence is not in the design any
  more` for a path whose occurrences do not hold one another); an
  occurrence or design that shows no solid body: `the chosen occurrence
  shows no solid body to save as a single body: show the bodies to keep
  first` (`the design …` for the root), or `… shows only surface or mesh
  bodies: only solid bodies go into a single body`. No file is written.
  The query answers with `blocked` instead of an error, for the
  application's menu.
- **The file.** A single-file design (version 2), written atomically; it
  opens, and inserts with `insert_component`, as a design with one
  component (the root) and one body, which drawings draw as any body.

Code: `core/model/src/document/single_body.rs`
(`Document::save_as_single_body`, `Document::single_body_plan`,
`SingleBodyPlan`), `core/model-api/src/single_body.rs`. Tests:
`core/model-tests/assembly/src/single_body_3421_tests.rs` (a nested
subassembly with its own block and a component placed twice apart, posed
by a kept motion study step, saved from the root and from the
subassembly's occurrence: one base feature with one body of the visible
solids where they are placed, in the occurrence's coordinates, a hidden
component left out; inserted into another design as one occurrence with
one body and drawn in a base and a section view; the file the same after
the source moves; nothing written without a solid). The menu:
[app/COMMANDS.md](../../../../app/COMMANDS-3.md#save-as-single-body-mitcad3421).

### .f3d import with the timeline

`{"cmd": "import_f3d", "path": "part.f3d", …}` (C++ `Document::command`,
or `Document::import_f3d_timeline(path, json)` for the report alone)
imports an .f3d design with its timeline replayed as MitCad features
([core/import/README.md](../../../import/README.md)): parameters with
their expressions, sketches, construction geometry and features, each
checked against the file's ASM history; an item that cannot be replayed
becomes a base feature holding the file's bodies after it. The design's
components and occurrences come in as MitCad's and every item goes into
its component: the one whose bodies it changes, else the one that owns it
(the design's new-component operations are new bodies there). Occurrences
take the placements the file gives them at the end of its timeline; the
file's joints, as-built joints, joint origins, rigid groups and ground
items come in as [joint features](assemblies.md#joints) where they hold
there (else as as-built joints, with a warning), other assembly
relationships are skipped. The fallbacks, partial items and items
suppressed or failed in the file show on the timeline with the report's
notes ([The import's outcomes on the
timeline](#the-imports-outcomes-on-the-timeline)). One undo step
(`Import part.f3d`). The bridge handles the command
(`core/ffi-imports/src/f3d_import.rs`), not the model, because it needs the
file's bodies built with OCCT.

Sheet metal comes in as the [.ipt import](#ipt-import)'s does (as
`sheet_rules`, `sheet_face`, `sheet_flange` and `sheet_cut`): base and
edge flanges as flanges, open and flat hems as `sheet_flange`s of 180
degrees, rolled hems as flanges past 180 degrees with no wall, and
teardrop, rope and double hems as flanges with that `hem` form
(`core/import/docs/f3d-sheet-metal.md`, *Sheet metal*).

| Field | Meaning |
|---|---|
| `design` | the document of an `.f3z` package (its label or the part after `!`); when left out, the root design its `Manifest.json` names, else the one with the longest timeline |
| `dump` | an external dump (JSON, `core/import/SCHEMA.md` §2) replayed instead of the file's own design streams; the file still gives the bodies |
| `no_verify` | do not use the ASM history at all: no checks of the replay against its states, and no choices of the profiles, edges and bodies the decoded items leave open (only first guesses), nor a failing item's own state as its fallback (the final bodies stand in from it on); the replay may differ from the file, and the report says so (`history.not_used`, a last sentence of `replay_message`) |
| `no_fallback` | leave items that cannot be replayed out instead of using the file's bodies |
| `no_compare` | compare the final bodies by volume only, not by surface deviation |
| `geometric_tolerance` | mm, greater than 0 (default 0.01; the application's Preferences, Design, *Import tolerance*, which shows it in the unit of Default units for new designs and passes it here in mm): how far the replay's geometry may be from the file's where no exact result is. The decoded edges, faces and vertices are looked for in the replay within 0.001 mm first (a fillet's edge by its middle, ends, or circle centre, radius and plane), then within this tolerance; a match found so keeps the uniqueness rules, counts as `read` where the input was decoded and the match is unique, and the item's report gives its `geometric_deviation`. It is also the distance within which an item's new faces must lie on the file's in the history's geometric check (`core/import/docs/f3d-fallbacks.md`), and the distance a sketch's solved points may lie from the file's where the sketch's regions stay the file's (else 1e-4 mm); volume and area checks keep their relative tolerances |
| `retry_bodies` | `keep` (default), `replace` or `ask`: what a retry of an item on the file's stored state before it does with the replayed bodies that match that state (exactly, or within `geometric_tolerance`). `keep`: they stay, parametric, and only the bodies that differ are brought to the state (nothing differs: no retry, and the item takes the file's bodies if it fails); `replace`: the stored bodies replace them too; `ask`: the user is asked through the document's job (`JobControl::question`, `answer`) the first time a retry would replace a body that matches, and the answer holds for the rest of the import, its tries and the documents it refers to (kept without a job). See *Retries on the file's exact state* in `core/import/docs/f3d-fallbacks.md` |
| `time_limit` | seconds; after them the remaining items take the file's bodies without trying definitions. One limit from the start of the import, reading the file included: the documents the design refers to and every try `hang_limit` runs again have what is left of it, not the whole limit again (a try run again after it says so in a warning); bringing in the stored bodies and saving come after it. It also ends the reading of the file: the import then fails and the document stays as it was. Every file may be read for 30 s however little of the limit is left; a document the design refers to that takes longer is reported as failed and its components stay empty. A cancel of the document's job ends the reading of the design opened at once, that of the documents it refers to after 30 s |
| `last_item` | a timeline index (`mitcad-cli import-f3d --last-item`): the timeline is replayed up to that item, and the modelling items after it take the file's bodies without trying definitions, as after a stop (the report's `stopped` and its warning name the first of them; the final bodies are compared by volume only). For tests that check items before the end of a long timeline. Not passed on to the documents the design refers to |
| `replay_items` | ranges of timeline indices, `[[75, 79], [121, 121]]` (`mitcad-cli import-f3d --replay-items 75-79,121`): only the items in them are replayed. The modelling items outside them take the file's bodies without trying definitions, those in a row as one base feature right before the next item replayed, which so starts from the file's state before it; sketches, planes and the assembly's items outside them are still made, on the bodies as they are then. A warning says that only some items were replayed. It uses the file's history, so it does not go with `no_verify`. For tests that check some items of a long timeline. Not passed on to the documents the design refers to |
| `own_start_time_scale` | a factor above 0 (default 1) on the time an item is first tried from its own start, the state before the operations no item names right before its own (half of `item_seconds`: 30 s): the checks of a debug build give its slowdown (`mitcad-cli import-f3d --own-start-time-scale`), so that an item that gives its state that way does not hang on the build or the load beside it. It scales a thread's sizing offset's 2 s too, the other short time of a route tried first. The item's other routes keep their times. Passed on to the documents the design refers to |
| `item_seconds` | seconds above 0 (default 60; `mitcad-cli import-f3d --item-time`) one timeline item's definitions are tried; an item out of its time takes the file's bodies. The first route, from the item's own start, has half of it, times `own_start_time_scale`. `time_limit` still ends the whole import, and one kernel operation has the kernel's own limit (300 s) whatever the item's time. Passed on to the documents the design refers to |
| `hang_limit` | seconds without progress after which the import is taken to hang in the geometry kernel (a new document only; the import makes progress between kernel calls, also in its own long loops, so only a kernel call that does not return counts): the import runs on a thread of its own and is run again with the item it hung on taking the file's bodies (hung comparing the final bodies: by volume only; elsewhere: the stored bodies without the timeline); the report warns. The try given up stops once its kernel call returns (before its next item or definition; a definition's long kernel operations stop inside) and its result is dropped. While it still runs after another `hang_limit`, the next try starts beside it only below 70 % of the tightest memory limit, waiting up to `hang_limit` again for it; at 85 % the import ends with an error and the document stays as it was. Hung before the first item once `time_limit` is over, the timeline runs again with every modeling item taking the file's bodies before the stored bodies alone are tried. Reading the file is under the limit too: where it makes no progress for that long, the import fails and the document stays as it was; a slow file that is read on is no hang |
| `text` | `import_f3d_timeline` returns a readable report |
| `report_path` | also write the JSON report to this file |
| `list` | `import_f3d_timeline` only lists the designs: `{"designs": [{"label", "items"}]}` |
| `memory_limit` | MiB the import may take besides the process's own limits: low on memory (85 % of the tightest limit, or from 50 % on growing so fast that it would get there within 0.1 s; always watched), the import cuts the definition being tried short and tries no more until the memory recovers; those items take the file's bodies, and the report's `low_memory` (`item`, `name`, `memory`, `items`) and a warning say so (`core/import/docs/f3d-performance.md`, *Memory*) |
| `threads` | how many threads the import uses at once (default 1, the application gives the logical cores up to 8): workers evaluate the definitions ranked after the one being evaluated, each on its own copy of the document, and the import takes their results in rank order; the file's bodies are read and the history's bodies built ahead of the replay on the same threads; the documents the design refers to are imported side by side, as many at once. It is the same import as with one thread, only faster (`core/import/docs/f3d-performance.md`, *Definitions evaluated in parallel*, *Work beside the replay*, *Documents of an assembly imported side by side*) |
| `learn` | a directory for the learning dump: one JSON line per modelling item with its raw record, its candidates and the one the history accepted (`core/import/docs/f3d-learning.md`, *Learning the undecoded inputs*); `MITCAD_IMPORT_LEARN` when left out |
| `references` | folders searched for the documents the design refers to (its components of other documents), besides the reference folder next to it (`<design> vN.refs`): see [Components of other documents in an .f3d design](#components-of-other-documents-in-an-f3d-design) |
| `reference_files` | files of documents the design refers to, by the documents' URNs (`{"urn:…?version=2": "C:/…/Part v2.f3d"}`; the application's file dialogs); their folders are searched too |
| `skipped_references` | URNs of documents the user chose not to give: reported `skipped` rather than `missing` |
| `no_references` | the components of other documents stay empty (no document is imported) |
| `list_references` | `import_f3d_timeline` only lists the documents the design refers to and where their files are, importing nothing: `{"documents": [{"document", "name", "version", "occurrences", "file", "design", "found", "note", "parent", "depth"}], "folders", "warnings"}`; documents found are followed into their own references (`parent`: the URN of the document that refers to one) |
| `accept_deviations` | which items whose decoded definition builds a result that deviates from the file's stay parametric with it (see [Deviating results kept at import](#deviating-results-kept-at-import)): `true` or `"all"` every one, an array of timeline indices (`[88]`) or `"88,93"` those; left out, `false` or `"none"` (the default): none, they take the file's bodies. Not passed on to the documents the design refers to |
| `count_items` | `import_f3d_timeline` only counts the timeline items the import with the same options (`design`, `dump`, `references`, `reference_files`, `no_references`) replays, importing nothing: the design's and those of each document it refers to that the import imports, found and planned as the import plans them and each counted once however often and on whatever level it is referred to: `{"items": <sum>, "designs": [{"file", "design", "items"}]}`, the design first, then the documents depth first in the design's order. The application's import process prints the sum as the progress dialog's total; `mitcad-cli import-f3d --count-items` |

The result: `file`, `design`, `items` (timeline items), `counts` (items
per outcome: `parametric`, `partial`, `fallback`, `skipped`), the
`verdict` of all its designs ([Import reports](#import-reports)) and
`report`, per design (`report.designs[]`):

- `parameters` (imported, as values, renamed, skipped, mismatched);
- `items`: `index`, `name`, `type`, `outcome`, `features`, `verified`,
  `note` (the agents' text, with the sketch's ids) and `note_message`
  (the same in plain words, which the import report shows; [Notes in
  plain words](#notes-in-plain-words)), `component` when not the root,
  `geometric_deviation` (the largest distance in mm beyond 0.001 mm at
  which a lookup of its decoded inputs took the replay's geometry for the
  file's, when one did), `exact_retry` when it was tried again on the
  file's stored state before it (`state`, `bodies` (`keep` or
  `replace`), the replayed bodies `kept` and `replaced` and whether it
  `matched` there), `seconds` and `evaluated_seconds` ([The time of each
  item](#the-time-of-each-item)), `deviation` or `accepted_deviation`
  ([Deviating results kept at import](#deviating-results-kept-at-import));
- `retry_question` (`item`, `answer`: where the import asked about those
  bodies, and the answer), `geometric_tolerance` (the option used);
- `history` (`states`, `built`, `matched`, `reached_end`; `not_used`:
  true when `no_verify` turned the history off);
- `bodies`: each of the file's stored solids with `file_volume`, the
  replayed body it matched, `volume_difference`, `max_deviation`,
  `relative_difference` (missing when the boolean differences did not
  finish in time, were left out because every sample lay within 0.01 mm,
  or gave more than the deviations allow), `file_faces` and
  `mitcad_faces` (the faces of both), `file_split_faces` (where the
  replayed body has fewer faces: how many of the file's are its splits
  and slivers that the replay need not make, faces narrower than the
  geometric tolerance and all but one of the pieces of a face the replay
  has whole);
- `extra_bodies`;
- `warnings`, among them one that names the final bodies that are not
  those stored in the file (`the final bodies differ from those stored in
  the file: …`): a stored body the replay has none for, a volume more
  than 0.01 % (1e-4 relative) from the file's or a number of faces other
  than the file's (fewer by no more than `file_split_faces` counting as
  the file's), a replayed body the file does not store;
- `components` (`components` made, `occurrences` placed, `external`
  occurrences of other documents placed as occurrences of empty
  components, `linked` those of them filled from their documents' files,
  `placed_inside` the captured positions inside them that placed copied
  occurrences, `items` per component);
- `joints` (`joints` that came in as joints, their `fixed_sides` and
  `inserted_sides` (on components of other documents), joints
  `kept_as_built`, `as_built` joints, joint `origins`, `grounded`
  occurrences, captured `positions`, `skipped` items, `ungrounded`:
  unground items);
- `references` (the documents the design refers to), `appearances`,
  `upright` for a design modelled with another up direction (all three
  below), `stopped` when the import was stopped, `low_memory` when it ran
  low on memory;
- `replay_result`, `replay_message` and `replaced` ([The replay's
  result](#the-replays-result)),
  the rows' `row_status` and the design's `verdict` ([Import
  reports](#import-reports)).

#### An .f3d design's length unit and up direction

The design comes in with its length unit (`millimeter`, `centimeter`,
`meter`, `inch` or `foot` in the file; `set_units`), its parameters with
their own units. A design modelled with Y up (its Front view looking
along -Z with +Y up) is turned after the replay so that it stands on Z
up as MitCad models: Front shows its front and Top looks down on it. The
turn is Reorient Design's ([Reorient
Design](solid-features.md#reorient_design): 90 degrees about X for Y up),
part of the import's undo step, so the design stays parametric, its
sketches on the turned origin planes, and its coordinates and exports are
those of the turned design. The report's `upright`: `up` (the design's
up direction, `+Y`), `matrix` (the turn's rows), `turned`, and `error`
with a warning where Reorient Design refused the turn; the design then
lies as modelled. A design modelled with Z up, or one without a Front
view along the axes, is not turned; the documents a design refers to are
never turned (its placements of them are in their own coordinates).
Where the design opened is not turned because the file does not tell its
up direction (no standard Front view, or one off the model axes) or
because the import was stopped before the turn, `upright` says so too:
`turned: false` and `error` (`the file keeps no standard Front view`,
`its Front view is not along the model axes`, `the import was stopped
before the design was turned`), `up` and `matrix` where the up direction
is known (without one, no `up` and the identity), and a warning that the
design lies as modelled and Reorient Design turns it. A design modelled
with Z up has no `upright`. How the file says it: `core/import/docs/f3d.md`,
*Units and up direction*.

#### Appearances and materials of an .f3d file

The import gives the replayed bodies the file's appearances and
materials, after the replay (part of its undo step):

- Each appearance a body, face or occurrence uses becomes one document
  appearance ([Appearances](app-and-agents.md#appearances)), once per
  asset of the file: id `f3d_<name>` (`f3d_paint_enamel_red_glossy`;
  `_2`, … where taken by another), named by the name given to it in the
  file, else its description (`Paint - enamel red glossy`). Its
  parameters come from the asset: the base colour of its shader (sRGB as
  stored, a linear one encoded), roughness, metalness (metals 1), the
  index of refraction (from an opaque surface's reflectance, or a
  transparent one's own) and transmission (transparent and glass ones 1).
  Images of the user's own, which the file holds, are embedded as its
  `texture` ([Textures](app-and-agents.md#textures)): the base colour's and
  the roughness and normal maps, PNG or JPEG, with the file's size and
  rotation. The appearance library's images are not in the file: the stored
  colour or value is used, which for many woods and concretes is white.
  A document appearance of the same id and parameters from an earlier
  import is used again.
- A body gets its file body's appearance (`set_body_appearance`): the
  stored body the final comparison matched it with. Faces with
  appearances of their own get theirs (`set_face_appearance`): the faces
  of the replayed body through the stored face's point (every piece of a
  face the replay splits).
- An occurrence's appearance override goes to the bodies of its
  component and of the components inside it, where each is placed only
  there (MitCad keeps one appearance per body); the root component's
  override covers the design.
- A body gets MitCad's material (`set_body_material`) where the file's
  is one of MitCad's: the same name (its description up to the first
  comma, or the last part of its classification; also with a grade after
  it, `Aluminum 6061`; ABS written out) and its density within 2 %.
  Every material is listed in the report.
- A mesh body gets the physical material and the appearance its record's
  presentation envelopes name, as a body does, after the occurrences'
  overrides: one an override covers keeps the override's. They are
  counted with the bodies'.

The report's `appearances`: `bodies`, `bodies_set` (the stored design's
solids, and those whose replayed body got the file's appearance),
`faces`, `faces_set`, `materials`, `materials_set`, `overrides`,
`overrides_set`, `not_in_design` (body records of bodies the stored
design does not hold: a snapshot blob's copies of bodies the history
holds, bodies taken by later operations), `hidden` and `hidden_set` (the
file's bodies whose light bulb is off, and those hidden; left out when
none), `appearances` (each made: `id`, `name`, `asset`, `schema`,
`preset`, `base_color`, `notes` on what MitCad's parameters do not hold
— translucency, emission, bump maps, an image's offset — and `texture`:
the image the colour comes from, as the file names it, with its `size` and
`offset` in mm and `rotation`; `maps`: the images of its other maps by
MitCad's map name, `roughness`, `normal`, `bump`, `cutout`; and
`missing_images`: those of all these images that the file does not hold,
left out when none; the others are the user's own, embedded in the
appearance unless a note says why not),
`physical_materials` (`asset`, `preset`, `name`, `category`,
`classification`, `density` kg/m³, `mitcad`, `bodies`) and `gaps` (what
did not come in, and why). The readable report gives a line
`appearances: bodies x/y, faces x/y, …`, and where images are missing a
line `appearance images not in the file: <appearance> (<image>, …), …`.
Left out when the file has none.

#### Components of other documents in an .f3d design

A design whose components come from other documents (inserted designs,
fasteners) does not hold those documents. The import imports each
document the design refers to from its own file first, with its history
and its own references (references of references, 16 levels at most; a
document that refers back to one being imported is not; each with the
options' time and hang limits of its own), then replays the design with
each such component an empty component placed by its occurrences, copies
the documents into those components with their histories before its
first item, so that every occurrence shows its document where the file
places it, and replays the items with them in place: the joints,
as-built joints, relationships and grounded occurrences whose sides are
inside them (a level of their paths is an occurrence of the other
document) or on their occurrences find their frames on the copies' faces
and edges, and the entities the design's inputs name in them (bodies,
faces and edges of the other document: a combine's tool, an extrusion's
face) are found in the other document's own history and among the
copies' bodies. While the items are replayed the document's body view
(`Document::bodies`) leaves the copies out, since the replay matches the
design's own history, which holds none of their bodies; the captured
positions of occurrences inside them place the copies' occurrences, as
`capture_position` features of those components at the end of the
timeline. MitCad's file links (`ExternalLink`) are to `.mitcad` designs
and keep only bodies, so the copies are of the documents' designs,
parametric where their own import is, one component per document shared
by its occurrences. All of it is the import's one undo step. A document
that is placed in several places is one copy whose own occurrences a
captured position moves in all of them (where two disagree it is left
out).

A document's file is the first of:

- a file given for it (`reference_files`);
- the design of the `.f3z` package being imported that its
  `DesignDescription.json` names for the URN (else for another version
  of the same document, with a note);
- the file `references.json` of the reference folder next to the design,
  of a folder given with `references`, or of the folder the design is in
  when that is a reference folder itself (a design opened from another
  design's reference folder has its documents beside it), names for its
  URN (the version the design uses; else another version of the same
  document there, with a note), the folder's own design (the root of its
  tree) being the file `<design> vN.f3d` beside the folder `<design>
  vN.refs` (the design a derive was made in, read for the derive's
  placement);
- another design of the same `.f3z` package whose `Manifest.dat` lists
  the GUID the design keeps after the URN (the one listing the fewest
  GUIDs; never the package's root design or one being imported);
- a `.f3d` file of those folders (and of the given files' folders) whose
  `Manifest.dat` lists the GUID the design keeps after the document's URN
  (a file named `… v<version>.f3d` first; never the design's own file);
- last, where the folder the design is in is none of those folders, a
  `.f3d` file of it that is the document itself: its `Manifest.dat`
  lists the GUID, its own design does not refer to that GUID (a design
  that places the document is not it), and it lists no superset of
  another such file's GUIDs; of those, the ones named for the version the
  design uses (`… v<version>.f3d`) where there are any. Several such
  files leave the document missing with the note *several files in the
  design's folder could be this document*; the design's own file and the
  files of the designs being imported around it are never taken, and at
  most 500 files of the folder are read.

The listing (`list_references`) and the import find the same files. The
command line never asks; the application asks for each document not
found (*Files* in [app/COMMANDS.md](../../../../app/COMMANDS.md)).

`report.designs[0].references`: per document `document` (its URN),
`name` (the package description's or the reference folder's, else the
file's name without ` vN`), `version`, `file`, `found` (`chosen`,
`reference folder`, `package`, `by its GUID`, `beside the design`),
`status` (`linked`, `missing`, `skipped`, `failed`), `note`,
`components` (MitCad's), `occurrences`, `items` (its own import's items
by outcome) and `references` (its own); and of its own import
`fallbacks` (each item that fell back to the file's bodies,
`name: why`), `light_bulbs` (as the design's), `joints` (as the
design's, when it has any) and `seconds` (how long its import took; left
out where the import had already imported the document for another
reference, which the copies share); and `stored_bodies` and
`matching_bodies` (the solids its file stores and those its import's
bodies match by volume within 0.1 %; left out when 0, and in its line of
the text `; x of its y stored solids match by volume`). A package's top
design stores no solids of its own: the Import Report's volume line then
sums these over its linked documents, each document once (`x of the y
solids stored in its linked documents match by volume`), and a design
without any stored solid says so instead of `0 of the file's 0`. A
warning names the documents not imported; their components stay empty.
`references.json`:

```json
{"format": "…", "format_version": 1,
 "design": {"name": "Assembly", "versionId": "urn:…?version=1", "version": 1,
            "children": [{"name": "Part", "versionId": "urn:…?version=2", "version": 2,
                          "file": "Part v2.f3d", "children": []}]},
 "files": ["Part v2.f3d"]}
```

(`versionId` is the URN the design names the document by; `file` is
relative to the folder; `format` is the name the folder's writer gives
the format, checked; other keys are left alone.)

#### Stopping an .f3d import

The import is not undone as a whole, so a job does not cancel it. Run
under a job (`attach_job`, [Progress and
cancellation](core.md#progress-and-cancellation)), the job's cancel is a
request to stop early: the definition being tried is cut short, the
modelling item being replayed and the ones after it take the file's
bodies without trying definitions, as after `time_limit` (note `the
import was stopped`; sketches and construction geometry still come in),
the final bodies are compared by volume only, and the command succeeds
with what was imported. `report.stopped` has `item` (the timeline index
of the first item given up) and its `name`, no `item` when the stop came
after the last one; a warning says so too. The job's test delay slows
each definition tried. `import_f3d` without the timeline is not stopped
by a job.

#### Deviating results kept at import

An item whose decoded definition builds a result that is not the file's
(its result does not measure as its history state, or the volume it adds
or removes or its new faces are off the file's,
`core/import/docs/f3d-history.md`, *Matching rules*) takes the file's
bodies; its report entry has `deviation`, how far off the result was
there:

| Field | Meaning |
|---|---|
| `volume_change` | mm³ the item adds (negative: removes) |
| `file_volume_change` | mm³ the file's operation adds or removes |
| `volume_difference` | the first minus the second |
| `relative_difference` | that against the file's change (missing when it changes nothing) |
| `largest_distance`, `area_beyond` | the largest distance (mm) of the result's new faces from the file's state after the item, and the share (0–1) of their area farther than the tolerance |
| `file_largest_distance`, `file_area_beyond` | the same of the file's new faces against the result |
| `body_volume`, `stored_body_volume` | mm³ of the bodies the item changed, after it, and of the file's bodies its operation changed |
| `tolerance` | the geometric tolerance (mm) the faces were measured with |
| `reason` | why the result is not the file's |
| `accepted` | whether it was kept |
| `missing_edges` | a rounding or chamfer the geometry kernel fails with all its decoded edges, built with some of them: the edges it leaves out (left out when none) |
| `faces` | `[{"body", "face"}]`: faces of the imported design where it deviates (of the stored geometry standing in for it; of the result where kept), for the application to select |

With `accept_deviations` naming the item, it is parametric instead: its
definition is added again (`outcome` `parametric`, `verified` false, the
note saying so) and the entry has `accepted_deviation` with these numbers
(`accepted` true) instead of `deviation`; its features get the timeline
note *Deviation from the file accepted at import: …*. The items after it
replay on its result; each body it changed counts in the comparisons with
the history with its difference from the file's body taken off, so a
later item is checked by what it changes itself (a later item that does
not give its state there takes the file's bodies, and the file's body
replaces the deviated one from then on, with its own `deviation`), and
the final comparison does not replace those bodies. The text report
lists the deviations not kept (`deviating result (not kept): …`).

#### Dump IR features and their MitCad definitions

How the importer maps IR features (`core/import/SCHEMA.md` §5.3) to the
definitions above. Lengths in the IR are cm (× 10), angles rad; values
bind to parameters by name; B-rep fingerprints are resolved to MitCad
names before the feature. A `Path` is dumped as its `PathEntity` items:
sketch curves (`sketch_entity`, the curve's imported id) →
`{"sketch", "curves"}`, edge fingerprints resolved against the replay →
`{"body", "edges"}` (a path mixing sketches or bodies is unsupported).
"Fallback": the item takes the file's bodies. Where the stream decoder
gives a combine's target and tools, a hole's points or a pattern's or
mirror's objects, the definitions built from them are tried first, then
those the file's history suggests without them.

| IR `objectType` | MitCad | Fields |
|---|---|---|
| `FilletFeature` | `fillet` | each `edgeSets[]` item a set: `ConstantRadiusFilletEdgeSet` → `constant` (`radius`), `ChordLengthFilletEdgeSet` → `chord_length`, `VariableRadiusFilletEdgeSet` → `variable` (`startRadius`, `endRadius`; `midRadii` with `midPositions` → `mid`), an asymmetric set (`offsetOne`, `offsetTwo`, `isFlipped`) → `asymmetric` (`distance1`, `distance2`, `flip`; `offsetOne` on the face on the left of the file edge's direction, the other face with `isFlipped`, the other way round a guess the history may pick); `continuity` Curvature (or legacy `isG2`) → `curvature` with `tangencyWeight` → `tangency_weight`, except on an asymmetric set, which the file rounds with the conic whatever its flag says (that reading only after the conic ones, as a guess); `isTangentChain` → `tangent_chain`; `isRollingBallCorner` → `rolling_ball_corners`; entities that are faces → `faces`, a feature → its faces. a variable set takes `"law": "natural"` and, as one edge without a tangent chain, the `start_vertex` at the file edge's start point; a set with mid radii is matched within the plain tolerance. G2 and asymmetric sets and setback corners follow MitCad's own conventions, so they are matched against the history within 0.5 %; what the kernel cannot build falls back |
| `ChamferFeature` | `chamfer` | `EqualDistanceChamferEdgeSet` → `equal_distance`; `TwoDistancesChamferEdgeSet` → `two_distances` with `reference_face` = the face left of each edge (sets split by face), `isFlipped` → `flip`; `DistanceAndAngleChamferEdgeSet` → `distance_angle` with `reference_face` = the face right of the edge, `isFlipped` → `flip`; `cornerType` `ChamferCornerType`, `MiterCornerType`, `BlendCornerType` → `corner` `chamfer`, `miter`, `blend` (miter and blend matched within 0.5 %) |
| `ShellFeature` | `shell` | `inputEntities` faces → `faces`, a body → none; `insideThickness`, `outsideThickness`, `isTangentChain`, `shellType` RoundedOffset → `rounded` |
| `DraftFeature` | `draft` | `inputFaces` → `faces` (one feature per body), `plane` (a planar face or a plane) → `plane`, `draftDefinition.angle` → `angle`, `isTangentChain` → `tangent_chain`; `flip` for a face (the `.f3d` file pulls out of the material) or `_ipt_flip` (the `.ipt` decoder's, from the pull direction it read), the other way a guess after it; a second angle and a parting-line draft about one face as guesses; a zero angle, several neutral faces or parting faces → fallback |
| `OffsetFacesFeature` (Press Pull) | `offset_face` | `faces` (one feature per body), `distance` |
| `DeleteFaceFeature` | `delete_face` | `deletedFaces` by their names (one feature per body); the faces are found among the replay's by a point on them |
| `ReplaceFaceFeature` | `replace_face` | `targetFaces`: a construction plane → `plane`, one face → `face` (a planar face of a body the replay lacks → a fixed plane), all faces of one body or a body → `body`. Dumps do not record the faces replaced (`sourceFaces` or `inputFaces` are read when a dump has them): the history gives them, the faces of the body the next state changed whose points are not on its faces in that state; listed in full with `tangent_chain` false. Matched against the history within 0.5 %; without a history, or with a target the replay lacks (a curved face of a surface body), fallback |
| `SplitBodyFeature` | `split_body` | `splitBodies` → `bodies`, `splittingTool` → plane / face / body / sketch (a plane the file does not keep comes with the geometry it kept), further tools of the file's selection (`splittingTools`) → `more_tools`, `isSplittingToolExtended` → `extend`; IR body names after the step name the pieces |
| `RemoveFeature` | `remove_body` | `itemToRemove` (a body) → `bodies`; the body leaves the history's states from the replay's on |
| `SplitFaceFeature` | `split_face` | `facesToSplit` (a point on each piece) → `faces` (one feature per body), `splittingTool` (a sketch, a construction plane or a face) → `tool`; without the faces the history gives them, else fallback |
| `CombineFeature` | `combine` | `targetBody` → `target`, `toolBodies` → `tools`, `operation` (Join/Cut/IntersectFeatureOperation), `isKeepToolBodies` → `keep_tools` (tools consumed: the history's copies of them are left out from the combine's state on); `isNewComponent`: the combine goes into the component the import puts the item in |
| `MirrorFeature` | `mirror` | `patternEntityType` + `inputEntities` → `objects` (Faces → faces of one body, Features, Bodies; not Occurrences), `mirrorPlane` (origin `XY`/`XZ`/`YZ` → origin plane; other construction planes → a fixed plane from `geometry`; face fingerprint → face), `isCombine` → `combine` (the stream decoder's, then the other way as a guess; not given: separate copies, then joined), `patternComputeOption` → `compute` |
| `RectangularPatternFeature` | `rectangular_pattern` | `directionOne/TwoEntity` → axes (origin X/Y/Z, edge, fixed from `directionOne/Two` when the entity is null or a sketch line), `quantityOne/Two`, `distanceOne/Two`, `isSymmetricInDirectionOne/Two`, `patternDistanceType` (Extent/Spacing), `patternComputeOption`, `suppressedElementsIds` → `suppressed_elements` matched by `outputs.patternElements[].transform`; without directions (the oldest item version) the history checks guesses: direction one along an origin axis, two across it at 90°, 60° or 120°, both symmetric or not (`core/import/docs/f3d-history.md`). For this and the circular and path patterns, tapped holes among the features come with their threads, then (inferred) without them: a pattern whose copies the file keeps as plain bores |
| `CircularPatternFeature` | `circular_pattern` | `axis` (a sketch circle or arc: the axis through its centre, the line the stream decoder's `_f3d_axis` gives where the sketch faces the other way; an axis entity not found: that line), `quantity`, `totalAngle` → `angle`, `isSymmetric`, `patternComputeOption`, `suppressedElementsIds` |
| `PathPatternFeature` | `path_pattern` | `inputEntities` → `objects`, `path` (one sketch curve → `{"sketch", "curve"}`, lines and arcs of one sketch → `{"sketch", "curves"}`; edges are not translated), `quantity`, `distance`, `patternDistanceType`, `startPoint` → `start`, `isFlipDirection` → `flip`, `isOrientationAlongPath` → `along_path`, `isSymmetric`, `patternComputeOption`, `suppressedElementsIds`. The stream decoder gives the flip, orientation and symmetry, and instead of `startPoint` the patterned objects' centre → `start_point`; a pattern of features that made no body → `combine`. Where a flag is not given: the default, then the other way as a guess the history checks ([core/import/docs/f3d-history.md](../../../import/docs/f3d-history.md#path-patterns-mitcad468)) |
| `MoveFeature` | `move` | bodies of `inputEntities`; `transform` (rigid, cm) → `free` matrix, or `moveFeatureDefinition` (`TranslateXYZ`, `TranslateAlongEntity`, `Rotate`, `PointToPoint`, `PointToPosition`) to keep it editable; moves of faces are unsupported |
| `CopyPasteBody` | `move` with `copy: true` | `sourceBody` (decoded from the file's item inputs), an identity `free` move; a cut and paste into another component is not translated, and one whose body the file lost keeps the cached result |
| Align (not in the API) | `move` (`free`) or `align` | |
| `ScaleFeature` | `scale` | `inputEntities` (bodies), `point` (origin point → origin, vertex, else fixed), `isUniform`, `scaleFactor`, `xScale`, `yScale`, `zScale`; `_about_centre` of the `.sldprt` decoder → a `construction_point` `body_center` of its body before the scale, which is about that point |
| `SurfaceCutFeature`, `SurfaceTrimFeature`, `SurfaceExtendFeature` of the `.sldprt` decoder | `split_body` with `keep`; a `trim_surface` per trimmed surface; `extend_surface` | [core/sldprt](../../../sldprt/README.md#what-the-history-reads-since-mitcad6547) |
| `Box/Cylinder/Sphere/TorusFeature` | `box`, `cylinder`, `sphere`, `torus` | sizes from `parameters.model` by `createdBy` (`DistanceX` the width and `DistanceY` the length of a box); the placement (not in the API) from the stream decoder: `plane` (the plane or face), `frame` and `placement` (4x4 matrices in cm: the point `p` of the primitive's own frame is at `frame * placement * p`; the box's width along its x, its length along y, its height along z; the cylinder's, sphere's and torus' base or centre at the origin, the axis z), `operation`, `participantBodies`, a torus' `torusPosition`; the matrices are expressed in the frame MitCad gives the plane (a box whose edges run along it and whose base lies in it, an axis along its normal), a face the replay has not (the history state lacks it) by the replay's planar face in the same plane |
| `SweepFeature` | `sweep` | `profile` → `profiles` (as for extrude), `path` → `path`, `guideRail` → `guide_rail` with `rail_point` `plane`, `orientation` (Perpendicular/ParallelOrientationType), `twistAngle` → `twist_angle`, `taperAngle` → `taper_angle`, `profileScaling` (SweepProfileScale/Stretch/NoScalingOption) → `profile_scaling`, `distanceOne`/`distanceTwo` → `extent` `partial` unless both 1, `isDirectionFlipped` → `flip` (with a guide rail the other way first; then the other direction where a partial extent or a rail makes it differ), `operation`, `participantBodies`; `guideSurfaces` → `guide_surfaces` (each face found by its fingerprint, as other face inputs, with every piece of it the replay splits; a `guideRail` given with them is not used; perpendicular only; faces without geometry → fallback); a path or guide surface on another component's body → `body_links`, the sweep in its profile's component; a path edge the replay splits → its pieces in order; `extent` FullExtents and `isSolid` false → fallback. From the stream decoder, which gives a profile's sketch only and neither `orientation`, `profileScaling` nor `isDirectionFlipped`, the history picks among the sketch's regions, `distanceTwo` 0 as none or as given, both directions, perpendicular then parallel (scale, then stretch and none with a rail) |
| `LoftFeature` | `loft` | `loftSections[]` by `index`: `entity` a profile → `profile`, a face → `face`, a path of a body's edges (`PathEntity` items of `BRepEdge`s, or one edge; the section of tangent and smooth conditions) → `face`, the face of that body the edges go round (each of them borders it and it has no others), a sketch point, a construction point or a vertex → `point`; first and last `endCondition`: `LoftFreeEndCondition` → none, `LoftPointSharpEndCondition` → `point_sharp`, `LoftDirectionEndCondition` → `direction` (`angle`, `weight`, `"fit": "quarters"`), `LoftTangentEndCondition` → `tangent`, `LoftSmoothEndCondition` → `smooth`, `LoftPointTangentEndCondition` → `point_tangent` (`weight`); `centerLineOrRails` with `isCenterLine` → `centerline`, else `rails`; `isClosed` → `closed`, `isSolid` false → `surface`; `operation`, `participantBodies` (the IR has no ruled loft). A loft with end conditions or rails is kept when it matches the history within 0.5 % (see [loft](sweeps-surfaces.md#loft)). A profile without its area (the stream decoder gives its sketch only) is each of the sketch's regions in turn, the history picking, at most twelve choices of all sections |
| `PipeFeature` | `pipe` | `path`, `sectionType` (Circular/Square/TriangularPipeSectionType) → `section`, `sectionSize` → `size`, `isHollow` with `sectionThickness` → `thickness`, `distanceOne`/`distanceTwo` → `extent`, `operation`, `participantBodies`. Without `sectionType` and `isHollow` (the stream decoder): a solid circle first, then hollow with `sectionThickness`, square and triangular, the history picking |
| `CoilFeature` | `coil` | the sizes (`parameters.model` by `role`), `coilType` (`PitchAndRevolution`, `RevolutionAndHeight`, `PitchAndHeight`, `SpiralCoilType`) → `helix`, `sectionType` → `section`, `sectionPosition` → `section_position`, `isClockwise` (the default is true: a right-handed helix) → `clockwise` (inverted), `angle` → `angle`, `plane`, `frame` and `placement` as for the primitives (the coil must rise along the plane's normal and start on its x axis), `operation`, `participantBodies` |
| `RibFeature`, `WebFeature` | | not translated (fallback): no inputs are recorded besides thickness and depth |
| `RibFeature` of the `.ipt` and `.sldprt` decoders | `rib` | `ribCurves` (`PathEntity` items of sketch curves in order along the chain) → `curves`, `thickness`, `thicknessLocation` → `thickness_location`, `extent` (`to_next` or `depth`), `_ipt_flip` (the decoder's flip that grows the rib to the side the file's does) → `flip`, the other side as a guess after it, `extendEnds` → `extend_ends`, `participantBodies` → `participants`; `_ipt_rib_error` (what the decoder could not settle) → fallback |
| `BoundaryPatchFeature` of the `.ipt` decoder | `patch` | `profile` (profile references measured by area and centroid, as an extrusion's) → `profiles`, the sketch's regions picked as an extrusion's are; regions alike as guesses |
| `SpurGearFeature` of the `.ipt` decoder | `sketch`, `extrude`, `circular_pattern` | a generated spur gear's teeth: the sketch of the gap between two teeth on `startPlane` (origin or construction plane, by `frame`), its points dimensioned with `numberOfTeeth`, `tipDiameter` and `rootDiameter` so that the teeth follow the parameters, each flank one arc through three points (half a gap of 1/8, 1/4 and 3/8 of the pitch on the root circle, 5/9 of the way out and on the tip circle); its cut by `width` against the plane's normal, `participantBodies` → `participants`; the cut's pattern about `axis`, `numberOfTeeth` → `quantity`, over a full turn. The item is all three features; `_ipt_gear_error` → fallback |
| `ThreadFeature` | `thread` | `inputCylindricalFaces` (resolved through `point_on_face`) → `faces`; `threadInfo`: `threadType` ISO Metric profile and other metric `M` sizes → `iso_metric`, ANSI Unified → `unified`, BSP Pipe Threads → `whitworth` with `G <size>-<tpi>` → `G <size>`, NPT and ANSI Taper Pipe Threads → `npt`, ISO Taper → `iso_taper`, others fallback; `threadDesignation` → `designation`, `threadClass` → `class` when MitCad lists it for the face's side (else left out), `isRightHanded` → `right_handed`; `isModeled` true → `modeled` with `diameters` from `majorDiameter`, `minorDiameter` and `pitchDiameter` and the `angle` the next history state shows on each face (one `thread` per face; Whitworth and ISO 7-1 fall back); a taper pipe thread (`isTapered`, the stream decoder's `_f3d_taper`) takes `diameters` where it starts: the pitch diameter at its small end grown by the taper over its length, the height above and below it, tried first without sizing the faces; `isFullLength` false → `length` (`threadLength`), `offset` (`threadOffset`) and `location` (`threadLocation`, swapped where MitCad's cylinder axis runs against the face's `geometry.axis`). First with an `offset_face` of each face to the thread's major (external) or minor (internal) diameter, as the file sizes threaded faces, and one of each chamfer at the face's ends (a cone about its axis from an end circle, narrowing away from a shaft, widening away from a bore) by the radial step times the cosine of its angle to the axis, so that it moves along the radius with the face as in the file; a rounding at the face's ends (a torus about its axis centred in an end's plane, its tube meeting the face along the end circle, with one other neighbour) keeps its radius and moves with the face, as the file moves the fillet under a screw's head: a `delete_face` of it before the offset and a `fillet` of the edge between the face and that neighbour with its radius after; then with a tube between the two radii (`cylinder`s and `combine`s) cut from or joined to the body, then without |
| `HoleFeature` tapped (`holeTapType` Tapped) | `hole` + `thread` | the hole with its diameter (then `tappedHoleInfo.minorDiameter`), and a `thread` on `hole<i>.wall` with the size of `tappedHoleInfo` (as for `ThreadFeature`; for `thread.isModeled` modelled with its diameters and the angle the thread's state shows on each wall, measured on the hole made alone first, one `thread` per angle), and for `thread.isFullLength` false `length` and `offset` from the hole's start (`low_end`); a taper pipe thread (cosmetic too) with its `diameters` at the start and `low_end` (the hole's start); then the hole without the thread. The stream decoder takes a hole's thread from its sub-items, else the thread that names the hole; a modelled or taper pipe thread's operations end the hole's state |
| `HoleFeature` | `hole` | `position` (the stream decoder: every point of `_f3d_positions`) on the planar face named by `holePositionDefinition` or through the point, `holeType` Simple/Counterbore/Countersink with `counterboreDiameter`/`Depth` or `countersinkDiameter`/`Angle`, `holeDiameter`, `tipAngle` (180° → `flat`), `extentDefinition` `DistanceExtentDefinition` → `distance`, `ThroughAllExtentDefinition` or `AllExtentDefinition` → `through_all` (others fall back; with the stream decoder's `_f3d_through_all` through all first, checked by the history), `isDefaultDirection` false → `flip`; one hole whose `holePositionDefinition` (`PlaneAndOffsetsHolePositionDefinition`) gives two edges and their distances → `face_offsets` first, on a cylindrical face one face and a distance from it → `cylinder_offset` first, unless the hole they give does not lie where the item's state has its hole (points round the inside of its wall in the state's material) while the point's does: then after the point; a tapped hole's modelled thread is checked against the thread's own state (the hole's last); without a position, the holes the history shows (tried after the decoded definitions) |
| `Joint` | `joint` | in the component its occurrence paths start in (`_f3d.context_component`); `occurrenceOne` → `a`, `occurrenceTwo` → `b` (`_f3d.path` of occurrence objects → occurrence uids, occurrences of components of other documents included: they are occurrences of empty components; a level inside one leaves the joint out); each side's stored frame (`_f3d.frames`, else `geometryOrOrigin*`) on geometry of the side's component that gives it (a joint origin, construction geometry, a circular edge, a planar face or a face of revolution, with a `frame_override` for the rest; on a component of another document its `"origin"`), else a fixed plane; `jointMotion` → `kind` (`slide_axis` by the motion's slot), the values the motions have where the file places the occurrences (from the frames: a joint that cannot hold there is not added), `rotationLimits` → `rz`'s and `slideLimits` → the slide's `limits` where they hold those values (else left out), the values → `position` where the rest value is another; `_f3d.opposed` → `flip`, `angle` → `angle`, `offset` → `offset` (an offset the file stores rounded takes the placements' value), `offsetX`/`offsetY` move `b`'s origin. Kept only where every occurrence stays where it was or goes where the file places it after the item or at the end of its timeline (the occurrences' `_f3d.placements`, else its last captured position, else its stored transform); else an `as_built_joint` of the placements with a warning ([core/import/docs/f3d-components.md](../../../import/docs/f3d-components.md#joints)) |
| `AsBuiltJoint` | `as_built_joint` | `occurrenceOne`/`Two` → `a`/`b`, `relative` from the placements at its point of the timeline (`_f3d.placements` checked against them, a warning where they differ), `jointMotion` → `kind`, its motion frame `origin` the recorded frame (on geometry of `b`'s component, else of `a`'s, else fixed on `b`), its limits where the recorded placement is the file's and they hold 0 (a rest value other than 0 → `position` 0) |
| `RigidGroup` (an as-built joint of motion type 11) | `rigid_group` | `occurrences` → the occurrences of its component they are or are in (members below the top level and inside components of other documents move with them); with the component's own geometry among them, rigid `as_built_joint`s of each to it |
| `JointOrigin` | `joint_origin` | in the owning component: `geometry` → geometry that gives the frame before `angle` and `offsetZ` (`"origin"` for the component's origin point, a face or edge, else a fixed plane), `angle` → `angle`, `offsetZ` → `offset`; checked against the file's frame, else that frame fixed |
| `GroundOccurrence` | | `occurrence` → the occurrence is grounded; with `isGrounded` false (an unground item) it is freed again: an occurrence ends grounded where its last ground item grounds it |
| `Snapshot` (captured position) | `capture_position` | one per component whose occurrences it places: `positions[]` (`occurrence` paths from the item's component, `transform` there; for a captured position of joints' values, the occurrences whose `_f3d.placements` name it) → each occurrence at its placement in its parent; positions inside components of other documents and of grounded occurrences are left out (`partial`) |
| `GeometricRelationship` | `constraint_set` | in the component its rows' paths start in, a row per decoded constraint (`rows[]`): side two → `a`, side one → `b` (a point or an axis on a plane: it → `a`, the plane → `b`); each frame (`_f3d.frames`) on geometry of the component the path ends in that gives its plane, axis, circle or point (nearest the picked point first), else fixed geometry with the frame; on a component of another document fixed geometry there; two planes, a plane and a circle, a point or an axis on a plane, two axes → `align`, two circles → `insert`, a centring → `center` (`a`, `a2`, `b`, `b2`), an angle → `angle`; `flip` and the sign of `offset` (the parameter, negated where MitCad's normal is the other way) from the references where the file places the occurrences; a side inside a component of another document whose document is not linked goes on that component's occurrence in this design, its frame moved by where the file places the side's own occurrence inside it (the placement kept with its faces and edges, `_f3d.context`); rows that do not hold there, sides inside components of other documents without that placement and circles on components of other documents are left out with the reason ([core/import/docs/f3d-components.md](../../../import/docs/f3d-components.md#assembly-relationships)) |
| `TangentRelationship` | `constraint_set` | one `tangent` row between the planar, cylindrical or spherical faces the file's points lie on (`flip` where they touch inside); else left out with the reason |
| Items the stream decoder names by their class only (`ComponentInsert`, `Group`, `FlangeFeature`, ...) | | those without geometry are skipped with what they are, the others are not translated (fallback) with the reason ([core/import/docs/f3d-components.md](../../../import/docs/f3d-components.md#items-without-a-translation)) |

### Import reports

Every import command's result (`import_f3d`, `import_fcstd`,
`import_ipt`, `import_iam`, `import_ifc`, `import_rvt`,
`import_solidcraft`, `import_dwg`, `import_3dm`) says of each row of its
report whether it is fine, and of the whole import in one line
(`mitcad_import::report_status::annotate`, `core/import-base`). Each
item also says how long it took, and the stored bodies' builds say where
their time went.

#### Row statuses and the verdict

- Each row (an item of `items`, the replay's `bodies` against the
  file's, an `.ipt` part's `imported` and `skipped` bodies, an assembly's
  `files`, an IFC file's `products`, a SolidCraft design's `features` and
  `joints`, a building project's `import.levels`, a drawing's or a `.3dm`
  model's `components`) gets `row_status` (`ok`, `warning`, `error`) and
  `row_status_message`, what it means in plain words ("came in fully
  parametric", "came in as a fixed body: its history could not be
  replayed", "matches the file's body (volume +0.0002 %)").
- The replay's `bodies` also get `name` (the body's name, without its
  uid), and the replayed bodies the file does not have are listed as
  `extra_body_rows` (`name`, `row_status`, `row_status_message`).
- Each design (an `.f3d` file's `report.designs[]`, every other import's
  `report`) gets `verdict`, and the result gets the `verdict` of all its
  designs: `{"status": "ok"|"warning"|"error", "message", "rows": {"ok",
  "warning", "error"}, "warnings"}`, `warnings` the count of the report's
  warnings. The status is `error` when a row is, else `warning` when a
  row is or the report has a warning, else `ok`. The message: "Everything
  came in: all 11 features parametric, the body matches the file.",
  "Came in with 2 warnings.", "1 feature could not be imported; 1
  warning." A design whose replay the stored bodies replace has a verdict
  that says so first ([The replay's
  result](#the-replays-result)).

| Status | Rows |
|---|---|
| `ok` | parametric; a FreeCAD object that came in as a body, a component, occurrences or part of another's result; an item left out as the file has it (its note: suppressed or rolled back in the file, no geometry of its own, no mesh stored, a FreeCAD result that is the shape before it); a valid body; a body within 0.01 % of the file's volume (`BODY_VOLUME_TOLERANCE`) and 0.01 mm of its bounding box (`BODY_BOX_TOLERANCE`, the imports' geometric tolerance) with the same number of faces; a file found and imported; an IFC product that came in; a SolidCraft feature with nothing to bring in; levels and blocks |
| `warning` | partial; fallback; a parametric item with an accepted deviation; a body past the tolerances or with other faces; a body whose validity could not be checked; a replayed body the file does not have; a body of the file that came in as stored at the end of the replay for a replayed one that differed (`stored`); a sub-assembly that contains itself; a part that came in as its stored bodies because its replay failed, or some of whose features came in partly or as fallbacks, or whose replay the stored bodies replace; an IFC product partial or not imported; a SolidCraft feature without a counterpart |
| `error` | an item skipped for another reason; a body of the file the import has none for; a body not built or not valid; a file not found or not imported; a part some of whose bodies are missing or not valid; an IFC product or a SolidCraft feature that could not be built |

The final bodies' warning (`the final bodies differ from those stored in
the file`) starts past 0.01 % of the volume, where the row turns a
warning. The import's notices keep their own levels, by the items'
outcomes: an item that came in as asked is information, one that came in
partly, as a fallback or not at all is a warning, and so is each of the
report's warnings.

Tests: `core.import-base` (`report_status.rs`: the statuses, the
tolerances, the verdicts, the plain notes), `core.import-replay`
(`final_bodies_that_differ_are_a_warning`) and the UI tests
`tools/ui-import-report-status-test.sh` (app/COMMANDS.md, "A status on every
row, and a verdict").

#### Notes in plain words

An item's `note_message` says the import's own wording plainly
(`report_status::plain_words`); `note` keeps the import's words for
agents and the log. The plain words hold for the design's own items, the
items of its linked documents, and the timeline's import notes of a
partial item or a fallback ("Partly imported: …", "Stands in for …"):

- "edges whose dressup ASM history state 5 has" is "edges found from the
  file's fillet history", "2 curves within 0.00001 mm of the edges of the
  face it lies on put on them" is "2 curves snapped onto the face's
  edges";
- a distance written with an exponent as a plain number ("1.957e1 mm" is
  "19.57 mm", below a thousandth "less than 0.001 mm") and an angle in
  radians in degrees ("turned by 1.5708 rad" is "turned by 90°"): an
  as-built joint's gap;
- the occurrence a joint would move without its name ("it moves one of
  its occurrences by 1.792 mm");
- the constraints and dimensions a sketch left inactive by their kinds,
  without their ids and the curves they hold ("1 dimension inactive, not
  met in the file: angle"; several of a kind counted, `2 × coincident`;
  a list the note cut short ends "and others");
- a constraint's type as the file names it in words
  ("RectangularPatternConstraint" is "rectangular pattern").

The report of a package with linked documents lists every partial item
of its linked documents with its cause in these words ([the items of
linked documents in the import
report](linked-designs.md#linked-items-in-the-import-report)).

Code: `core/import-base/src/report_status.rs` (`plain_words`). Tests:
`core.import-base` (`the_causes_of_partial_items_are_said_in_plain_words`)
and `cli.f3d_reported_package_item_notes`
(`tools/cli/ctests/f3d-reported-package-item-notes.cmake`,
`f3d-package-item-notes-test.py --reported`: a document of the reported
package under `MITCAD_F3D_REPORTED`, an assembly of four documents
imported alone with the documents it refers to; its own items and each
linked document's items by outcome are the exact counts, each partial
item with its index, kind and cause, the causes in plain words; skipped
without the package).

#### The time of each item

Each item of an `import_f3d` report (`report`'s `items`) that the replay
takes one by one has `seconds`: how long the replay spent on it, to the
hundredth, on the import's clock, which leaves the machine's load out;
missing for an item not replayed one by one. An item whose definitions
were evaluated also has `evaluated_seconds`: the part of its `seconds`
spent evaluating them on the item's own document or waiting for a worker
that evaluates one ahead, to the hundredth, on the same clock (missing
when there was none, or all in under 0.005 s). The rest of the item's
time is its translation (the profile's regions, the regions by the
stored bodies, a cut's walls), its checks and a fallback, so a slow item
shows which took its time. Being measured, both may differ between two
imports of one file that otherwise give the same report; tests comparing
whole reports leave them out. The ctests `f3d.corpus_designs.*` print
each design's three slowest items by their places on the timeline
(`slowest items: #88 30.61 s, …`).

With `MITCAD_IMPORT_TRACE`, the trace's cuts of the final bodies that
differ are bounded, and their time is not counted against the minute of
the final bodies' comparisons, so the trace does not change which bodies
are compared.

The `.sldprt` part report (`import_sldprt`'s `report`) gives the times
in its history's `replay.items` (`index`, `type`, `outcome`, `seconds`,
`evaluated_seconds`), and the part's `step_seconds` on the import's
clock: `stored_bodies` (the stored bodies built), `history` (the feature
history read, replayed, compared and, when not kept, undone) and `rest`
(the stored bodies taken in, the checks, the report). The ctests
`sldprt.corpus.*` print both for every part of 30 s or more, by its
content's id. Each of its `bodies` has `build_steps` too: where that
body's build went, in words (each step in seconds, the build before
healing split into curves, surfaces, rolling-ball blends walked and
faces' loops walked, and the edges healing projected by surface kind);
the corpus ctests print it for a slow part's bodies of 100 stored faces
or more. A part that took 30 s or more, or ran over its time
limit, in the run before is imported with the trace
(`MITCAD_IMPORT_TRACE`, kept in the test's work folder as `<content
id>.trace.log`); the test prints the trace's gaps of 2 s or more (at
most 40, the line before and after each) and its last line, with the
part's file name and stem replaced by `<part>`. A slow part's slow step
so is named in the next run of the test, with no run of its own; the
trace changes no result.

Code: `core/import-replay/src/report.rs` (`ItemReport::seconds`,
`ItemReport::evaluated_seconds`), `lib.rs` (`replay_item`,
`try_candidate_for`), `ahead.rs` (`evaluate`), `refs.rs`
(`compare_bodies`), `core/ffi-imports/src/sldprt_import.rs`
(`import_part_report`), `core/ffi-imports/src/sldprt_history.rs`,
`tools/cli/f3d-designs.cmake`, `tools/cli/sldprt-corpus.cmake`. Tests:
`core/import/src/tests/ahead_tests.rs` compares the items without them.

#### Build steps of stored bodies

A part file's stored bodies are built from their B-rep data, healed,
oriented, checked and measured (`geometry/src/brep_import.cpp`,
`build_body`). The ASM converter of the `.f3d` and `.ipt` imports
(`core/asm`) makes a shell's inner faces that the file stores as offsets
with approximations farther off than the import's tolerance as exact
offset surfaces, so a body with many such faces builds several times
slower.

- Each build records its steps' times (`BuildReport::steps`): `built`,
  `healed`, `healed again` (the healing again of split faces, touching
  wires, crowded edges and invalid bodies), `oriented`, `checked`,
  `measured`, `boxed` and `checked again` (those that ran; with the
  trace on also `counted`). `MITCAD_IMPORT_TRACE` prints them per body
  (`brep build trace: a body of N stored faces: …`), the orientation and
  the check apart from the healing again.
- `import_ipt` without the history: each body of `imported` has `steps`
  (step name: seconds). `import_iam`'s `part` has `build_steps`, the
  same added over the part's bodies (empty for a replayed part), so that
  the corpus reports show where a slow part's import goes.
- A healed body found valid as checked after healing is not checked
  again after it is measured (the same shape, the same check); a body
  that is not valid there, or one built without healing, is checked
  after measuring, with its problems in the report.
- The stored-body builds that keep only the build's volumes, area and
  validity (the bridge's `build_brep_body`, which the `.ipt`, `.sldprt`,
  `.3dm` and `.dwg` imports of stored bodies and the boundary bodies
  use) make no box of their own (`BuildOptions::box`, OCCT's optimal box
  of every face); the model boxes a body itself when it needs one.

Tests: `core/tests/test_brep_import.cpp` (the cube's steps: checked
once, boxed; without the box and without healing) and
`core/tests/test_exchange.cpp` (`import_ipt`'s bodies have `steps`,
checked once, not boxed).

### The replay's result

The final comparison of a history replay (`.f3d`, `.ipt` with its
history, an `.iam`'s parts) runs after its last fallback, which brings
the file's stored bodies in where the replayed ones differ; the bodies
compared then match because they are the file's own. Each replayed
design's report (`import_f3d`'s `report.designs[]`, `import_ipt`'s
`report.design`) says what its replay came to:

- `replay_result`: `matching` (replayed, the replay's own bodies match
  the stored ones: the only full replay), `replaced` (replayed, but the
  file's stored bodies replace results that differed: at the end, for
  items that fell back, or after a stop), `differs` (replayed without
  fallbacks, its bodies differ from the stored ones), `not_replayed`;
- `replay_message`: the same in words, by places, with no names, ids or
  coordinates ("Replayed, but the file's stored bodies replace results
  that differed: at the end, stored body 2 of 2 came in. The replay
  first deviates from the file at timeline item 7."); with `no_verify`
  a last sentence says that the history was not used;
- `replaced` (when the result is `replaced`): `bodies` (the places, from
  1 in the order of `bodies`, of the stored bodies the last step brought
  in), `taken_out`, `sheets`, `fallbacks` (timeline indices),
  `first_deviation` (the timeline index of the first item whose result
  deviates from the file's) and `cut_short_at`;
- each row of `bodies` the last step brought in has `stored: true`, and
  its `row_status` is `warning` ("came in as the file's stored body: the
  replayed body differed");
- the verdict of a design whose replay is `replaced` starts "The replay
  differed from the file: its stored bodies replace what differed." (of
  several, "2 replays differed from the file: their stored bodies replace
  what differed.");
- `import_ipt`'s result has `replay_result` too (`not_replayed` when it
  brought the stored bodies in without its timeline); its `replayed`
  means "with its timeline";
- `import_iam`'s parts: a part replayed with its history keeps `outcome`
  `replayed` and has the part's `replay_result` and `replay_message`;
  `parts.replayed` counts those that are not `replaced`, `parts.replaced`
  the others, whose file row is a warning ("found and replayed, but its
  stored bodies replace what the replay could not match") and whose
  notice says "1 part was replayed, but its stored bodies replace what
  the replay could not match".

The summary text's first line ends with the result (`part.f3d: 12
timeline items: …, 2 skipped; replay replaced by stored bodies`), and
the corpus runs count designs by it (`core/import/README.md`, *Corpus
test*). Details: `core/import/docs/f3d-fallbacks.md`, *A replay the
stored bodies replace is not a replayed one*.

Tests: `core.import-replay`
(`the_replay_result_tells_a_replaced_replay_from_a_matching_one`),
`core.import`
(`a_replay_whose_body_the_stored_one_replaces_is_not_reported_as_replayed`),
`core.import-base`
(`a_replay_the_stored_bodies_replace_is_not_reported_as_replayed`,
`a_part_whose_replay_the_stored_bodies_replace_is_a_warning`).

### The import's outcomes on the timeline

The importers that replay a history (the `.f3d` and `.ipt` imports,
FreeCAD documents) leave on the features they make what their report
says of them: an **import note**, in the definition state and the design
file (a feature's `import_note`), so that a saved import shows it when it
is opened again. The report's texts are the source: the timeline's notes
are made from the report at the end of the import.

- A fallback's base feature (`base` with `replaces`; one per component
  that changed) says which items it stands in for, each with the report's
  note as the reason: `Stands in for Extrude5 (its result is not in the
  file's history)`; items in a row with the same reason share it
  (`Stands in for Fillet2, Fillet3 (the import was stopped)`), and after
  eight the rest are counted (`and 37 more items (see the import
  report)`). A base feature the import added for another reason (the
  bodies brought to a history state exactly, the stored bodies at the
  end) has the report's warning about it.
- An item that came in partly (`partial`) has `Partly imported: ` and the
  report's note (`left out: 3 constraints ...`).
- An item skipped because it was suppressed or failed in the file
  becomes a placeholder at its place ([Placeholders:
  placeholder](#placeholders-placeholder)). Items skipped for having no
  geometry (occurrences, groups, relationships the import does not
  translate) get none.
- An `.f3d` item suppressed in the file whose definition translates comes
  in as that feature, suppressed, with the note `suppressed in the file;
  not checked against the file's history`; unsuppressed, it builds
  (status `warning` with the note, which an edit clears). Only where its
  definition does not come in is it a placeholder (`suppressed in the
  file; its definition did not come in: ...`). Suppressed sketches come
  in suppressed, their note ending `suppressed in the file`.
- An `.f3d` modelling item after the file's timeline marker (rolled back
  in the file) whose definition translates comes in as that feature after
  the marker (status `rolled_back`), with the note `rolled back in the
  file (after its timeline marker); not checked against the file's
  history`; the timeline marker is before the first such item. Where its
  definition does not come in it is a placeholder (`rolled back in the
  file (after its timeline marker); its definition did not come in:
  ...`).

A feature with a note has the status `warning` while it builds (the
note first in `error`, before its evaluation's warnings); a placeholder
stays `suppressed` with the note as its `error`; a failed feature shows
its error. The `timeline` and `feature` queries give the note as
`import`. A command that changes the feature's definition or one of its
dimensions (the parameters it owns) clears the note when the feature
then does not fail; renaming, suppressing and moving it do not, and undo
brings the note back. The notes of partial items and fallbacks are in
plain words ([Notes in plain words](#notes-in-plain-words)).

A fallback's base feature puts the file's bodies in place of those the
features before it build, so an edit before it does not show. When an
edit changes something before such a stand-in (a feature before it, the
parameters, tables or configurations) and the recompute builds again a
body the stand-in replaces, the stand-in warns: `Replaces the bodies of
earlier features: changes before it do not show`, a warning notice before
its note, status and level `warning`. It warns while it keeps its note;
undo takes the warning back with the edit. An edit that builds nothing
before it (one after it, a rename) leaves its note information. The
warning is not saved with the design.

| Command (Rust, `Document`) | Fields | Result |
|---|---|---|
| `set_import_notes` | `[(uid, note)]` (an empty note removes it) | one undo step `Import notes`, no recompute |
| `add_import_placeholder` | `name`, `item_type`, `note`, `component` | the placeholder, suppressed with the note (`Add <name>`) |
| `import_note`, `import_notes` | `uid` | the note of a feature; every feature's |

#### Placeholders: placeholder

An item skipped because it was suppressed or failed in the file (the
`.f3d` import's `suppressed in the file`, `the file keeps no result for
it ...`, `failed in the file: ...`; FreeCAD's `suppressed in FreeCAD`)
becomes a placeholder at its place, suppressed, named after the item
(when the name is free, else `Placeholder<n>`), its note the report's
note:

```json
{"type": "placeholder", "item_type": "ExtrudeFeature"}
```

It builds nothing; unsuppressed, it warns that it builds nothing. A
placeholder of an item the file suppressed only through an item it
depends on has a note ending `(suppressed through an item it depends
on)`.

Tests: `core.model` (`document::import_notes`: status, message, save and
reopen, an edit clearing the note), `core.import` (`timeline_note_tests`:
fallbacks, partial sketches and placeholders of an `.f3d` design).

### FreeCAD import (.FCStd)

`{"cmd": "import_fcstd", "path": "part.FCStd", …}` (C++
`Document::command`, or `Document::import_fcstd(path, json)` for the
report alone; Rust `mitcad_import_fcstd::import_fcstd(doc, path,
options)`, `import_fcstd_file` with a loader for linked documents)
imports a FreeCAD document's bodies in its structure, with its sketches,
history and parameters (`core/import-fcstd/src/`; the file is read by
`core/freecad`). One undo step (`Import part.FCStd`). How the import
works (stages, checks, readings tried, what falls back):
[core/import-fcstd/docs/freecad.md](../../../import-fcstd/docs/freecad.md#freecad-import-fcstd).

| Field | Meaning |
|---|---|
| `bodies_only` | the bodies only (FreeCAD's results), without the history, the sketches and the parameters |
| `text` | `import_fcstd` returns a readable report |
| `report_path` | also write the JSON report to this file |
| `reference` | a dump of the document by FreeCAD (`tools/freecad-export/dump.py`) to compare the import with |
| `set_parameters` | `{"Width": "60 mm"}`: parameters changed after the import, before the report measures it (to compare with a dump of FreeCAD's document after the same change) |

#### FreeCAD components, bodies and colours

- Components: `App::Part` and `Assembly::AssemblyObject`, placed by their
  placements (nested ones: subcomponents; hidden ones: hidden
  occurrences). A Body with a placement of its own, and an object a link
  shows, gets a component of its own (its origin the component's) with
  an occurrence at its placement. `App::Link` → an occurrence of the
  linked object's component per array element (`ElementCount`: the
  element objects' placements, else `PlacementList`; `VisibilityList`),
  placed by the link's placement in place of the object's own
  (`LinkTransform` false) or on top of it (true); a link to another
  document reads that file next to the imported one (missing: reported,
  left out); a scaled link → a scaled copy of the body. An assembly's
  grounded joint grounds its part's occurrence; other joints are left
  out.
- Stored bodies: `PartDesign::Body` and the Part workbench's leaf objects
  (with a stored shape that no other shape-bearing object consumes) not
  rebuilt by the history (all of them with `bodies_only`) are one base
  feature per component before the timeline (`FreeCAD bodies`, `FreeCAD
  bodies of <component>`), bodies named after the objects' labels, faces
  `<feature>:import(j)` in the shapes' face order. Hidden objects →
  hidden bodies. Objects without faces are left out with the reason.
- Colours, of stored bodies and of those the history makes alike: each
  colour of FreeCAD's view (0.21 `ShapeColor`, `Transparency` and
  `DiffuseColor` per face; 1.0 `ShapeAppearance`, one material or one
  per face) is one document appearance, `FreeCAD colour <r> <g> <b>`
  (with its opacity when not opaque), made once however many bodies and
  faces have it (`appearances` in the report). A body gets its object's
  colour (with colours per face the one most faces have), FreeCAD's
  default grey none; a face of another colour gets that colour's
  appearance (`set_face_appearance`): on a stored body the face at
  FreeCAD's index, on a rebuilt one (also one ending in a fallback) the
  face of the same geometry, found as references are; faces not found
  (merged by FreeCAD's `Refine`) are counted in a warning. The report's
  bodies give `appearance` and `face_appearances`. No physical
  materials.
- The document's `UnitSystem` (1.0 and later) sets the length unit.

#### FreeCAD sketches

A `sketch` feature per `Sketcher::SketchObject`, named after its label,
in the component of its Body or part, with FreeCAD's visibility. Plane:
an origin plane it is attached to, a datum plane the history made
(`"F4"`), a planar face of a body it is attached to
(`{"face": "F1:import(5)", "body": "F1.b0"}`), else the parallel origin
plane, else a hidden fixed construction plane; `frame` keeps the stored
placement. The root point is a fixed point at the origin, the H and V
axes fixed construction lines when used.

- Geometry: points, lines, circles, arcs, ellipses and elliptical arcs,
  B-splines (poles as control points; periodic and unclamped ones
  clamped exactly), Bézier curves; arcs of hyperbolas and parabolas as
  exact rational quadratic splines; construction and blocked (`fixed`)
  flags. Internal geometry: a B-spline's control point circles are its
  control points, its end knots its ends; an ellipse's axis lines stay
  construction lines held on it (`midpoint` at its centre, the major one
  ending at its major point, the minor one `perpendicular` with an end on
  the ellipse); foci, interior knots and the parts of hyperbolas and
  parabolas are left out.
- Constraints: horizontal, vertical (lines, two points), parallel,
  perpendicular (a line and a circle or arc: its centre on the line),
  tangent (two lines: `collinear`), equal, point on object
  (`coincident`; on an axis `horizontal_points`/`vertical_points` with
  the root point), symmetric (about a point: `midpoint` of a
  construction line between the points), block (`fixed`).
- Dimensions (driven for FreeCAD's reference ones): distance (`length`,
  `arc_length`, `distance`, `point_line_distance`, `line_distance`),
  DistanceX/Y (`horizontal_distance`/`vertical_distance` in the order
  that makes FreeCAD's signed value positive), angle (`angle` in 0..π,
  one line against the H axis, an arc's sweep below 180° between
  construction lines from its centre), radius, diameter.
- External geometry on a body the import made in the sketch's component
  is a linked projection by its MitCad name; other elements are fixed
  reference geometry; non-defining external geometry is construction
  geometry.
- The sketch the import makes for a binder of another component's sketch
  (a feature's profile or hole sketch) lies on the bound sketch's own
  plane with the sketch's `plane_link`, and a sketch attached to a face
  of such a binder on that plane with its `plane_link` too.

#### FreeCAD history

Every PartDesign Body and every Part workbench primitive, extrusion of a
sketch or of another object's faces, revolution of a sketch, face of
sketches, or operation is rebuilt as features in dependency order (ties
in document order), each checked against FreeCAD's stored shape of it;
one that cannot be rebuilt is a base feature of the stored shape that
`replaces` the Body's body (`fallback`), and one whose stored shape is
its base's is `skipped`. A Body's `Tip` before its last feature: the
features after it are replayed, then suppressed; a suppressed feature
(1.0's `Suppressed`): replayed and suppressed (`partial`). Bodies are
named after FreeCAD's objects, hidden and coloured as there (above).

| FreeCAD | MitCad | Readings tried |
|---|---|---|
| Pad, Pocket | `extrude` join / cut (the Body's first solid: `new_body`; participants the Body's bodies) on the profile sketch's material regions; Length → `distance`, ThroughAll → `through_all`, UpToFirst / UpToLast → `to_object` body (`through` for the last), UpToFace → `to_object` face or plane, UpToShape (1.0) → `to_object` of its one face or plane, of a whole object's body, or without shapes of the Body's body; `Offset` → `offset`; Midplane / SideType Symmetric → `symmetric` (`full_length`), TwoLengths / SideType Two sides → `two_sides` (1.1's `Type2`); TaperAngle(2) → `taper`; a custom direction (`UseCustomVector`, `ReferenceAxis`: FreeCAD's `Direction`) along the normal; off the normal → `extrude` with that `direction` (the lengths along it: FreeCAD's over the cosine with `AlongSketchNormal`; one length, two or symmetric; TaperAngle(2) → `taper`, grown in the profile's plane) | the regions inside an even number of wires (1.1), else the outer ones with their holes (1.0); the pocket against the normal (`Reversed` turns it), else the other way; the taper's and the offset's signs |
| Revolution, Groove | `revolve` join / cut; the axis: a sketch's H or V axis (its axis line), `Axis<n>` (its n-th construction line), `Edge<n>` (that line), an origin axis, a datum line, a straight edge; 360° → `full`, Midplane → `symmetric` (half each way), TwoAngles → `two_sides`, UpToFace, UpToShape (one face, a plane, a body) and UpToFirst → `to_object`, UpToLast → `to_object` of the Body's body `through` it (FreeCAD has computed none), a groove's ThroughAll → `full` | the angle's sign; up to an object also about FreeCAD's axis (`Base`, `Axis`) either way; a groove of another type also by its angle (FreeCAD 1.0's grooves read only Angle, Midplane and Reversed) |
| Fillet | `fillet`, constant radius, on the edges and faces (an edge FreeCAD merged: MitCad's pieces along it, by the two faces each lies between where every edge between them is a piece); `UseAllEdges` → a set of `all_edges` (every edge of the body when the fillet is computed, so edges a sketch edit adds are rounded too) | |
| Chamfer | `chamfer` `equal_distance`, `two_distances` (Size, Size2), `distance_angle` (Size, Angle); edges as for Fillet (`UseAllEdges` → `all_edges`) | `flip` both ways |
| Hole | `hole` at the profile sketch's circles' and arcs' centres (`sketch_points`), Diameter, depth (DrillForDepth taken off) or through all, flat or angled point, counterbore, countersink, counterdrill, Tapered → `taper` (90° less TaperedAngle; FreeCAD's drill point is as high as the straight hole's: the tip angle from the wall's end that gives it); a cosmetic ISO metric, Unified (UNC, UNF, UNEF: `1/4-20 UNC`), Whitworth (BSW, BSF: `1/4-20 BSW`; BSP: `G 1/4`), NPT (`1/4-18 NPT`) or tyre valve (ISOTyre, `5V1`) thread over the hole's depth → a cosmetic `thread` on the walls (the size from the version's list for the thread type, `ThreadSize[ISOMetricProfile]` in `data/enums.json`; the hole keeps FreeCAD's diameter), other threads left out (`partial`); a modelled ISO metric or Unified thread → first as a groove cut along a helix: per hole a fixed `construction_plane` through the axis, a `sketch` of the groove's section (60° flanks, the root P/8 wide at the major diameter plus the class's clearance; 1.1's quadrilateral, the older hexagon) and a `helix` cutting it from a pitch above the top as deep as FreeCAD's thread runs (through all: two pitches past the body), then the `hole`; then a modelled `thread` (MitCad's basic profile cut from FreeCAD's bore); both stay 1.3e-6 to 2e-6 (the groove) off FreeCAD's thread, so these fall back; NPT ones and those FreeCAD did not model fall back at once, Whitworth ones (MitCad's 55° profile with flat crests and roots) and tyre valve ones (FreeCAD rounds their crests) after the thread is tried | `flip` both ways |
| Mirrored, LinearPattern, PolarPattern | `mirror`, `rectangular_pattern` (1.1's second direction too), `circular_pattern` of the originals' MitCad features (`identical`), or of the body (TransformMode whole shape: `combine`, the copies joined to it; of a Body of several solids also `combine_any`, each copy joined to every body it touches); planes and axes as above (a sketch's V axis as a mirror plane: the plane through it along the normal); extent or spacing | the distance's or angle's sign |
| MultiTransform | of the originals' features: one transformation as that feature; two LinearPatterns → one `rectangular_pattern` of two directions; two Mirrored → both `mirror`s, a `construction_axis` where their planes meet (`two_planes`) and a `circular_pattern` of 2 about it (the half turn); otherwise (any sequence of Mirrored, LinearPattern and PolarPattern) each transformation a `mirror` or pattern of the one before (patterns of patterns). A Scaled transformation: first (or alone) → a `scale_pattern` of the originals (Occurrences, Factor), the transformations after it patterns of it; after others → the `scale` (Factor) of the pattern or mirror before it, with `scale_groups` (Occurrences) unless it has as many elements: FreeCAD scales the copies before it in that many runs, each about its own centre; more runs than that one's elements → the same scale counted over all the copies before it (`scale_copies`) on that one and on the patterns before it (after two LinearPatterns also one `rectangular_pattern` of two directions with `scale`); several Scaled transformations → their scales on the patterns before each (`scales` where one scales already), the factors multiplying. FreeCAD 1.0 and 1.1 leave out every copy but the original whose factor is 1 once a Scaled transformation follows others (0.21 keeps them; measured): those readings, first for 1.0 and 1.1, give each pattern the `skipped_copies` of its own such copies (the patterns after it still copy them). Of the whole body (TransformMode whole shape, 1.0 and 1.1) → the first transformation a `mirror` or pattern of the body, each next one of the one before (a pattern of patterns of the body: the body as it was at every product of the elements, FreeCAD's product of the transformations), all with `combine`; Scaled ones there as above (`scale_pattern` of the body first; scales, runs and `skipped_copies` of the body's copies), with `scale_center` the Body's origin (FreeCAD's centre in body mode, carried with each copy). Its transformations are no features of their own | the signs of the directions |
| Scaled (alone, not in a MultiTransform) | `scale_pattern` of the originals' features (Occurrences, Factor) | |
| Boolean | `combine` join / cut / intersect of the Body's body with the other Bodies' bodies | |
| Draft | `draft` of the faces about the neutral plane (a pull direction taken as its normal) | `flip`, the angle's sign |
| Thickness | `shell` (Skin; Pipe and RectoVerso as Skin, which FreeCAD's solids give) | inside or outside, rounded |
| AdditiveLoft, SubtractiveLoft | `loft` of the profile and section sketches' regions or planar faces of bodies (`face` sections), Ruled, Closed | |
| AdditivePipe, SubtractivePipe | `sweep` along the spine sketch's edges, Standard → `perpendicular`, Fixed → `parallel`, Frenet → `frame` `frenet`, Auxiliary → `frame` `auxiliary` along the auxiliary spine sketch's edges (`curvilinear` from AuxilleryCurvelinear, 1.1: AuxiliaryCurvilinear; the spine AuxillerySpine, 1.1: AuxiliarySpine), Binormal → `frame` `constant_binormal`, FreeCAD's `Binormal` turned by the pipe's Placement; with sections (Transformation Multisection) → `loft` of the profile and the sections with the spine as its `centerline` and the mode's `frame`, the Fixed mode a `loft` with `orientation` `parallel`; a profile that is a planar face of a body → the sweep's `profile_face`, a section that is one → a `face` section | Frenet also as Standard |
| AdditiveHelix, SubtractiveHelix | `helix` of the profile's regions about the reference axis: the pitch and the turns as the Mode gives them (Height / Pitch, Height / Turns), LeftHanded → `left_handed`, Reversed → `flip`; a cone's angle → `growth` `Pitch * tan(Angle)`, height-turns-growth's Growth → `growth`, both with `"construction": "freecad"` (`"freecad_0_21"` in files FreeCAD 0.21 or older saved); a subtraction outside the profile (Outside) → `intersect` | the hand and the direction both ways |
| Additive / Subtractive Box, Cylinder, Sphere, Torus, Cone, Prism, Wedge, Ellipsoid | `box`, `cylinder`, `sphere`, `torus` on a fixed plane at the placement; a cone and parts of a turn (Cylinder's and Cone's Angle, Sphere's latitudes and Angle3, Torus's section sector and Angle3): a section in a fixed plane through the axis turned about it (a construction plane, a sketch and a `revolve`); a prism: its polygon `extrude`d from a sketch on a fixed plane; skewed (FirstAngle, SecondAngle; a cylinder too) → `sweep` along the skew, `parallel`; a wedge: a ruled `loft` from its rectangle at Ymin to the one at Ymax (or a point); an ellipsoid: a `sphere` of Radius2 at the origin (a part of one: its section in the XZ plane turned about the z axis, Angle1 to Angle2 and Angle3 round), `scale` non-uniform (Radius3 / Radius2, Radius1 / Radius2), `move` to the placement and `combine` with the Body's body | |
| Plane, Line, Point (datums) | `construction_plane` (`offset` from an origin plane or a planar face when attached flat with only a normal offset; attached flat to an origin plane and turned a quarter or not at all, `offset` from the origin plane parallel to it by the offset's coordinate along its normal; turned about a line in its support's plane through its origin (its x or y axis or between) by a bound angle, `angle` from the support about that line; else `fixed`), `construction_axis`, `construction_point` (`fixed` at the placement); coordinate systems are skipped | |
| Part Box, Cylinder, Sphere, Torus, Cone, Prism, Wedge, Ellipsoid | the primitives as above, new bodies | |
| Part Extrusion of a sketch | `extrude` new body: LengthFwd (else, when LengthRev is zero too, the direction's length), LengthRev → `two_sides` (alone: one side against the direction), Symmetric, Reversed, TaperAngle(Rev); along the normal or a custom direction along it; a custom direction or an edge's (DirMode Custom, Edge: `Dir`) off the normal → `extrude` with that `direction` (the lengths along it, the tapers too); into faces (Solid off) → a surface `extrude` (`surface`, `curves`: the sketch's curves that are not construction), off the normal along the `direction`, tapered a surface `extrude` of the regions | the direction, the taper's sign |
| Part Extrusion of another object's faces | per face of the base's bodies (all of them; where another object uses the base too, the copy of its first body and its others) an `extrude` new body with `profile_face`, the lengths and TaperAngle(Rev) as above, along the face's normal, or off it along `Dir` with `direction` (a curved face only so, untapered; Solid on or off: a solid either way), then a base feature without bodies that removes the faces' bodies | the direction, the taper's sign |
| Part Extrusion of an object's edges | an object without faces that only Part extrusions use (a Part Circle, RegularPolygon, Polygon or Line, a Draft wire; any type the import has no translation of) is `included`; each extrusion makes a `construction_plane` (`fixed`: the object's placement where its edges lie in it, else the plane through its straight edge and `Dir`) and a `sketch` of the edges as fixed geometry on it, extruded as a sketch is (Solid on: its material regions, any number of loops; off: a surface extrusion of its curves); edges in no one plane (Solid off) → per plane they lie in a fixed plane, a sketch and a surface `extrude` of its curves along `Dir` (`direction`); a helix (a Part Helix from its Pitch, Height, Radius, LocalCoord, or one helix edge; Solid off) → a fixed plane, a sketch of a line from the helix's start along `Dir` and a surface `sweep` of it along a fixed `helix` path, `parallel`; a conical Part Helix, a helix among other edges, a spline in no plane (Solid off) → the walls of the planar edges as above and per curve in no plane such a sweep along its own fixed `helix` or `fixed_curves` path (the stored curve; a conical Part Helix its stored curves); `partial` (the object's own sizes are not carried over); what FreeCAD fails itself (a curved face, a helix or non-planar edges along the base's normal, tapered, or with Solid on) falls back with that reason | as for a sketch |
| Part Face of sketches | `patch` of each sketch's regions inside an even number of wires (FaceMakerClass Bullseye, Cheese, Extrusion; Simple where no wire lies in another; of nested wires a face filling each wire: a region without holes patched, one with holes patched, its outer opening patched (`boundary`) and the region's patch removed) | |
| Part Revolution of a sketch | `revolve` new body about a fixed axis (Base, Axis); 360° → `full`, Symmetric | the angle's sign |
| Part Sweep of sketches along a sketch | new body: one section → `sweep` along the spine's edges, several → `loft` with the spine as its `centerline`; Frenet → `frame` `frenet`; Solid off → `surface` | Frenet also at right angles to the spine |
| Part Sweep along or of other objects | a cylindrical Part Helix spine → a fixed `helix` path (Pitch, Height, Radius, LocalCoord, the placement); edges of an object with a body → the body's `edges`; edges of an object without one → one straight edge a fixed line, else a `construction_plane` (`fixed`) and a `sketch` of the edges as fixed geometry, the path its curves; a section of an object's closed planar edges → such a sketch's region, of one vertex → a fixed `point` section; the objects of edges or a vertex only Part extrusions and sweeps use are `included`; `partial` | as for sketches |
| Part Sweep, the remaining inputs | a conical Part Helix spine (Angle) → its stored curves as a `fixed_curves` path; edges in no plane of an object without a body → a `fixed_curves` path; one section of an open planar wire → a surface `sweep` of its fixed sketch's `curves`, of a wire in no plane → a surface `sweep` of `fixed_curves` (neither has caps); spines and sections of PartDesign features' results → their Body's body's `edges` and faces (the Body replayed for them); the spine and sections make no copy of a body and use none up; several sections of open wires or wires in no plane, and a section of several wires, fall back with that reason | as for sketches |
| Pad, Pocket, Revolution, Groove of several faces (`AllowMultiFace`) | one `extrude` or `revolve` per face (`profile_face`), the first with the feature's operation, the others joined to it (named " (face 2)", …), as many as there are | as for one face |
| Part Cut, Fuse, MultiFuse, Common, MultiCommon | `combine` (the first operand the target) | |
| Part Fillet, Chamfer | `fillet` / `chamfer` of the edge list: a fillet's edges of one radius a `constant` set, each edge of two radii a `variable` set of its own from the first radius at the vertex where FreeCAD's edge starts (`start_vertex`) to the second; unequal chamfer sizes `two_distances` | `flip` both ways; a fillet edge without a start vertex here (closed) its radii either way |
| Part Mirroring | `mirror` of the source's body (plane Base, Normal or 1.0's MirrorPlane), then a base feature without bodies that removes the source's body | |
| others (binders, Draft objects, plain shapes, …) | a base feature of the stored shape (scripted objects and plain shapes: `fallback_group` `no_counterpart`) | |

- Profiles of Pad, Pocket, Revolution and Groove that are not a whole
  sketch: a planar face of a body (`Profile` = (object, `Face<n>`);
  FreeCAD takes the first element the link names unless
  `AllowMultiFace`, with it each face, as in the table) → the `extrude`
  or `revolve` of that face (`profile_face`), along its outward normal
  with the extents of a sketch's (Length, TwoLengths, Midplane,
  ThroughAll, UpToFirst, UpToLast, UpToFace, UpToShape and their Offset;
  TaperAngle(2) → `taper`; a custom direction off the normal → the
  face's `extrude` with that `direction`, the lengths along it as for a
  sketch's) or by angles; chosen edges of a sketch (`Profile` = (sketch,
  `Edge<n>`, …) with 1.0's `AllowMultiFace`) → the sketch's regions
  inside the areas those edges bound (both readings as for a whole
  sketch); without `AllowMultiFace` FreeCAD takes the whole sketch
  whatever edges the link names, and so does the import.
- An operand of the Part workbench that a later object uses too is
  copied (`move` with `copy`) for each earlier use.
- The features of one FreeCAD object are named after its label, those
  that help the main one with a suffix (hidden when they are
  construction planes or sketches): `<label> (plane)` and `<label>
  (section)` of a cone, a prism or a part of a turn, `<label> (bottom
  plane)`, `(bottom)`, `(top plane)`, `(top)` of a wedge, `<label>
  (sphere)`, `(scale)`, `(placement)` of an ellipsoid (a part of one also
  `(plane)` and `(section)`), `<label> (mirror 1)`, `(mirror 2)`,
  `(axis)` of a MultiTransform's mirrors, `<label> (transformation 1)`,
  `(transformation 2)`, … of its chain of patterns and mirrors, `<label>
  (thread)` of a hole, `<label> (source removed)` of a mirroring, `<label>
  plane` of a sketch on an offset or turned construction plane.

#### FreeCAD parameters and expressions

Parameters and expressions (`freecad/params.rs`) come before the
timeline:

- User parameters: spreadsheet cells with an alias (named after it),
  cells an expression names by address (`<sheet>_B3`), VarSets' numeric
  properties (1.0), the history's feature properties that expressions
  refer to (`<label>_<property>`: `Pad_Length`), and sketches' named
  constraints. A name MitCad cannot take, or one several share, gets its
  owner's label in front. Each has FreeCAD's expression translated, else
  FreeCAD's value (a cell without a value that does not translate is
  `skipped`).
- Bound expressions become the expressions of the values the import
  carries over (pads' and pockets' lengths, offsets and tapers,
  revolutions' angles, fillets', chamfers' and holes' sizes, patterns'
  distances, angles and counts, draft angles, thicknesses, primitives'
  sizes, Part extrusions' lengths and tapers, sketches' dimensions), using
  the parameter made of the property where there is one (the feature, or
  the sketch for a named constraint, adopts it). Attachment offsets of
  sketches and datum planes: bound along the normal → a construction
  plane `offset` from the support; a bound turn about the support's x or
  y axis → an `angle` construction plane; turned a quarter (by a value)
  so that a bound side offset moves it along its normal → the parallel
  origin plane `offset` by that expression. A cone's and a partial
  cylinder's radii and height are length dimensions of their section
  sketches. Side offsets that only move a sketch or plane within itself,
  and turns about other axes or with shifts, keep FreeCAD's values.
- Translation: references (`Spreadsheet.Width`, `<<Sheet>>.B3`,
  `.Constraints.width`, `Sketch.Constraints.width`, `VarSet.Depth`,
  `Pad.Length`, `.Height.Value` as a plain number), units (`°` as `deg`,
  `gon` as `grad`, `thou` as `mil`, `"` and `'` as `in` and `ft`, `dm`,
  `nm`, `′`, `″` by their factors), `pi`, `e` as `PI`, `E`, `c ? a : b`
  as `if(c; a; b)`, `log`, `log10` as `ln`, `log`, `mod(a; b)` as `a %
  b`, `hypot`, `cath`, `cbrt`, `trunc`, `sum` and `average` (over ranges
  too) written out, `min` and `max` of several; FreeCAD's signs bind
  tighter than `^` and its `^` is left-associative (`-2^2` = `(-2)^2`). A
  unitless result where FreeCAD has a length or an angle gets FreeCAD's
  unit (`B3 * 1 mm`).
- Every translated expression is compared with FreeCAD's stored value
  (1e-9 relative; an integer property's expression is rounded,
  `round(Count / 2)`, when that gives FreeCAD's value); one
  that differs (`mismatched`) or does not translate keeps FreeCAD's
  value, with the reason in the report.

#### The FreeCAD import's result

The result: `file`, `design` (the document's label), `items` (objects),
`bodies`, `counts` (objects per outcome: `body`, `component`,
`occurrence`, `parametric`, `partial`, `fallback`, `included`,
`skipped`) and `report`:

- `program_version`, `schema_version`, `units`, `objects_by_type`;
- `items`: per object `index`, `name`, `label`, `type`, `outcome`,
  `note`, `bodies`, `component`, `stale` when its stored shape may be out
  of date;
- `bodies`: each with its `object`, `file` when from another document,
  `uid`, `name`, `component`, `kind`, `volume`, `area`, `center` in its
  component, `color`, `visible` (and `appearance`, `face_appearances`);
- `appearances` (the colours made);
- `placed`: where each body, part, link and array element of the
  document shows its geometry: `path`, `bodies`, world `volume`, `area`
  and `center`;
- `components`, `occurrences`, `files` and `missing_files` (linked
  documents), `stale`, `warnings`;
- `sketches`: per sketch `object`, `label`, `outcome`, `feature`,
  `component`, `plane`, FreeCAD's `geometry` and `constraints` counts,
  MitCad's `entities`, `mitcad_constraints`, `dimensions`, `error` of the
  solved points, `dropped`, `notes`, `dimension_sources`, `expressions`,
  `shape` against the stored shape, and the profile curves' `edges`,
  `length` and world `center`;
- `features`: the history in timeline order, per object `object`,
  `label`, `type`, `body` (its PartDesign Body), `outcome`, `features`
  (the MitCad features made), `mitcad` (their type), `check` against the
  stored shape (`volume`, `area`, `center`, `solids` and FreeCAD's,
  `distance`, `pass`), `notes` (which reading was kept, or why it fell
  back) and a fallback's `fallback_group`: `missing` (a translation
  MitCad does not have yet: the reason says "not translated"),
  `no_counterpart` (a scripted object, a plain shape, or one FreeCAD
  failed itself), `other` (translated, but it did not build or give
  FreeCAD's shape); the readable report counts them (`fallbacks by
  group: …`);
- `parameters`: per parameter `name`, `source`, `object` and its `cell`,
  `property` or `constraint`, `describe`, FreeCAD's expression
  `freecad`, MitCad's `expression`, `value`, `freecad_value`, `outcome`
  (`parameter`, `value`, `mismatched`, `skipped`) and `note`;
- `expressions`: every expression FreeCAD binds to a property: `object`,
  `path`, `expression`, `mitcad`, `outcome` (`parameter`, `expression`,
  `value`, `mismatched`, `unused`) and `note`;
- with `reference`, `reference`: `checked`, `differences`, `pass`
  (volumes of solids and areas within 1e-9 relative, world centres of
  mass within 1e-6 mm, places with bodies of the history
  (`placed[].replayed`) within the replay's 1e-6; sketches' edge counts,
  lengths and centres within 1e-6 relative; parameters' values against
  FreeCAD's values of the cells, properties and constraints within 1e-9
  relative). A place of stored shapes also has `placed[].fixed`: their
  `volume`, `area` and `center` with the kernel's plain fixed-point
  integration, as the dump measures; where the dump's measures are those,
  a difference is listed as not compared (MitCad integrates faces bounded
  by B-splines of many spans more exactly).

Tests: `core/freecad/tests/read/parse.rs`,
`core/import-fcstd/src/tests.rs` (mock kernel), `cli.import_fcstd`
(`tools/cli/fcstd-test.cmake`), `freecad.corpus` (`MITCAD_FCSTD_CORPUS`;
[core/import-fcstd/docs/freecad.md](../../../import-fcstd/docs/freecad.md#tests)) and
`tools/ui-import-formats-test.sh`.

### .ipt import

`{"cmd": "import_ipt", "path": "part.ipt", …}` (C++ `Document::command`,
or `Document::import_ipt(path, json)` for the report alone) imports an
`.ipt` part file (`core/ffi-imports/src/ipt_import.rs`, the reader is
[core/ipt](../../../ipt/README.md)); `import_ipt` with an `.iam` file is
the [.iam import](#iam-import). Two ways:

- **With its history** (the default when the file's definitions segment
  has features or parameters; stages 2 and 3): the part's parameters with
  their expressions, its sketches, work planes and features, decoded into
  the import's dump IR (`mitcad_ipt::design`) and replayed by the same
  importer as the `.f3d` import ([.f3d import with the
  timeline](#f3d-import-with-the-timeline)): each feature is checked
  against the state of the ASM history stored in the B-rep record that its
  operation made, and comes in as the bodies of that state where it
  cannot be replayed (`fallback`); the final bodies are compared with the
  stored ones.
- **Bodies only** (`bodies_only`, and files without definitions; stage
  1): one base feature per body (solids and sheet bodies), built from the
  file's B-rep record with OCCT.

Either way the triangles of the part's mesh features come in as mesh
bodies (`source` `PmGraphicsSegment#<record>`, `mesh` true, `closed`,
`triangles`; after the replay with the history). A part without bodies
and meshes opens empty with a warning that says why: its file holds none
("the part has no bodies: its B-rep record holds none, it lists none and
it has no mesh features"), or its result lists bodies that neither its
B-rep records nor its mesh features hold ("the part lists <n> bodies
that neither its B-rep record nor a mesh feature holds: they were not
imported"). A file whose bodies all fail to build is an error, "<file>
has no bodies to import (<n> could not be built)"; bodies of wires only
are left out with a warning.

Either way the document's length unit becomes the part's when the
document has no features yet (else a warning says so), and the bodies get
the part's material when MitCad's library has one of that name or id (case
does not matter). One undo step (`Import part.ipt`). A job does not cancel
it.

#### Sheet metal and light bulbs of an .ipt history

Sheet-metal faces, flanges on one edge and cuts through the sheet replay
as `sheet_rules` (named `Sheet rules <style>`, before the first face),
`sheet_face`, `sheet_flange` and `sheet_cut`.

Sketches and work planes come in shown or hidden as the file's browser
shows them (the light bulb is a flag of each record,
`mitcad_ipt::design::SHOWN`): a light bulb is kept where it differs from
MitCad's default (a used sketch shown, an unused one hidden, a work plane
hidden), and the design's report counts them in its `light_bulbs`
(`light bulbs: …` in its text). `hidden_by_file` counts items with a
known, off light bulb that came in hidden. `hidden_by_default` counts
items hidden with no light bulb read from the file. An `.iam` import's
components copy the part's light bulbs.

#### Options and result of the .ipt import

| Field | Meaning |
|---|---|
| `text` | `import_ipt` returns a readable report |
| `report_path` | also write the JSON report to this file |
| `reference` | a STEP file of the same part: each of its solids is matched with the imported solid of the closest volume and their volumes and areas compared |
| `max_relative` | the largest relative difference of a volume or area that passes (default 1e-6) |
| `deviation` | with `reference`, also the sampled surface deviation (as `compare_step`) |
| `bodies_only` | the bodies only, as base features (stage 1) |
| `no_verify`, `no_fallback`, `no_compare` | as for `import_f3d`: do not use the history (neither its checks nor its choices of what the decoded features leave open; the report says so); leave out features that cannot be replayed; compare the final bodies by volume only |
| `time_limit` | seconds after which the remaining features take the file's bodies |
| `hang_limit` | seconds without progress after which a geometry kernel call counts as hung (an empty document only): as for `import_f3d`, the replay runs again on its own thread with the item it hung on taking the file's bodies, a warning saying so |
| `last_item` | a timeline index (`mitcad-cli import-ipt --last-item`): the features after that item take the file's bodies without being replayed, and the final bodies are compared by volume only |
| `dump_path` | also write the decoded design (the dump IR, `core/import/SCHEMA.md`) to this file |
| `design_path` | replay this dump (as `dump_path` writes it) instead of the decoded design |

The command's result: `file`, `design` (the part number), `bodies` (the
number imported) and `report`: `format` (`ipt`), `part_number`,
`material`, `mitcad_material` (the material set, or null), `release` (the
release that saved the file, as it says), `units` (the document's new
length unit, or null) and `unit_code`; `records` (each B-rep record:
`source`, `asm_version`, `bodies`, `history_states` (the states of the
ASM history the record carries), `truncated`); `imported` (each body:
`source` `<segment>#<record>/<body>`, `solid`, `valid` (OCCT's checker),
`volume`, `raw_volume` (before the solids were oriented), `area`,
`faces`, `issues`, `messages` (the builder's, with what the checker
finds wrong), `feature` (its uid; with the history the feature that made
the body), `feature_name` (its name for a person, the one the import
report dialog shows), `bodies` with `uid`, `name`, `kind`; with the
history it lists the document's bodies after the replay); `skipped`
(bodies not built: `source`, `error`); `geometry` (the import of the
stored bodies only: `bodies`, or why there are none: `none` in the file,
or listed bodies `not found`); `warnings`; `seconds` {`read`, `build`};
and with `reference`, `reference`: `file`, `step_solids`, `solids`
(pairs: `step_body`, `step_volume`, `step_area`, `body`, `name`,
`volume`, `area`, `volume_difference`, `area_difference`),
`unmatched_step`, `unmatched_bodies`, `max_difference`, `max_relative`,
`valid`, with `deviation` `max_deviation`, and `pass` (every STEP solid
and every imported solid matched, all within `max_relative`, every
imported solid valid).

With the history the report adds `history` (true), `parameters` (the
definitions segment's parameter records: `records`, `model`, `user`,
`outside` (not the part's: annotations, reference dimensions, features'
own tables), `internal` (`RDxVar<n>`), `unread`), `expressions`
(`translated`, `agree`: evaluated to the stored value, `differ`,
`not_translated`, `computed` (parameters whose value the model computes,
not their expression: the stored value comes in), each `name: why`),
`features` (items with a history state), `features_with_states` (of
them, those whose state the history has), `counts` (items per outcome),
`design` (the importer's report: `items`, `parameters`, `history`,
`bodies`, `warnings`, as for `import_f3d`), `design_text` (its text),
`replayed` (false when the hang watchdog gave up on the replay outside
its items, so that the stored bodies came in without the timeline) and
`seconds` {`read`, `import`}.

Tests: `core/ipt` (`core.ipt`, no OCCT), the design replayed on the
mock kernel (`core.model.imports`, `core/model-tests/imports/src/ipt_design_tests.rs`), `core.exchange`
(`core/tests/test_exchange.cpp`), `cli.import_ipt*`, `cli.ipt_design_file`,
`ipt.corpus`
(`MITCAD_IPT_CORPUS`, [core/import/docs/ipt.md](../../../import/docs/ipt.md#ipt-import)),
`tools/ui-import-test.sh` and `tools/ui-import-formats-test.sh`.

### .iam import

`{"cmd": "import_iam", "path": "assembly.iam", …}` (also `import_ipt` with
an `.iam` file; C++ `Document::command`, or `Document::import_iam(path,
json)` for the report alone) imports an `.iam` assembly (stage 4;
`core/ffi-imports/src/iam_import.rs`, the reader is
[core/ipt](../../../ipt/README.md#assemblies)):

- Every distinct part file is imported once with the `.ipt` import, in a
  document of its own: its stored bodies, which become one base feature
  of a component of this document (the shapes shared, not copied), or
  with `history` its parameters and features replayed, that design copied
  into a component (`Document::add_component_copy`); each of its
  occurrences is an occurrence of that component, named after the file
  and the instance number (`part:2`) or the label the file stores.
- A sub-assembly is a component whose occurrences are placed in it the
  same way; each sub-assembly file comes in once, however often it is
  placed.
- Placements are the file's (cm become mm); hidden occurrences are hidden,
  grounded ones grounded, suppressed ones left out (counted).
- A placement that mirrors or scales comes in as a copy, as other imports
  copy the blocks they insert so: a component of its own at its parent's
  origin holds the part's bodies mapped by the placement, where the file
  has them, with the warning `<occurrence>: the placement mirrors or
  scales it; a copy is placed where the file has it`; a sub-assembly
  placed so is a component whose occurrences are copied the same way.
  Copies are counted (`copied`) among the placed occurrences; their
  checks compare the file's own placement.
- Referenced files are taken from `files` when a file is chosen for them
  (a chosen file that is not there is warned of and the search goes on),
  else found as saved, else relative to the assembly as it was when saved
  (the saved paths of both), else by the saved path's tail under the
  assembly's folder and the folders above it, else by name in the
  assembly's folder tree, then in the `search_paths` folders in order
  (with their subfolders; among several files of one name the one that
  is the referenced document, in whichever folder, else the first
  folder's whose path ends most like the saved one, of equals the one in
  the fewest folders). A part found by name
  is checked to be the referenced document: its own file list names the
  version id the occurrence stores (`identity`). A file not found is an
  empty component with the occurrences placed, marked with the saved path
  (`Document::set_component_missing_file`; the `components` query's
  `missing_file`, kept by the design file) for Locate Missing File
  ([Missing files of an .iam import](#missing-files-of-an-iam-import)),
  and the report names it. A mirrored or scaled copy of a missing file is
  not marked.
- Checks against the file: each occurrence's placement in the document
  against the transform the file displays it with (where the file keeps
  one), and each placed part's bodies (their bounding box in the
  component) against the range box the file stores for the document:
  they must lie within it, to 1 % of its diagonal (at least 0.05 mm); the
  stored box is not tight (curved faces make it larger), so how much
  larger it is (`box_slack`) is information only. The stored centre of the
  placed range box is compared too, for information only: the file does
  not always keep it up to date. A file that keeps no display transforms
  has `display.compared` 0, and the text says that the placements could not
  be compared.
- Components placed absurdly far from the rest, so that Fit leaves them out
  of the view, stay where the file has them; one warning says how many, its
  notice's `places` are their occurrences, and the report's
  `far_components` has their `count` and per component its `occurrence`,
  `name`, `bodies` and `distance` (mm).
- With `history`: a part whose replay fails (the `.ipt` import's error,
  also a replay the hang watchdog gave up on in every try) comes in as
  its stored bodies instead, as without `history` (not with
  `no_fallback`, where it fails); a part without a design history (no
  features or parameters) and one whose replay came in without its
  timeline (`replayed` false) come in as their stored bodies too. An
  item the watchdog gave up on takes the file's bodies within the part's
  replay, as in the `.ipt` import (`hangs`). Each part's outcome is in
  its file's `part`.
- Progress: every referenced file is resolved before the first part is
  imported, so that the parts are counted. With `MITCAD_IMPORT_TRACE` set
  each part file is traced on standard error, `import: [<s>] part <n> of
  <m>: <file>` when its import starts and `import: [<s>] part <n> of <m>:
  <file>: replayed in <s> s` (or `bodies`) when it is done; `<m>` counts
  the part files found. A part's replay traces its items as the `.ipt`
  import does, between those lines.

The document's length unit becomes the assembly's when the document has no
features yet. One undo step (`Import assembly.iam`); a job does not cancel
it.

| Field | Meaning |
|---|---|
| `text` | `import_iam` returns a readable report |
| `report_path` | also write the JSON report to this file |
| `search_paths` | more folders searched for referenced files by name (with their subfolders), after the assembly's folder tree, in order (`search` is accepted as another name) |
| `files` | files chosen for referenced files: an object from the saved path as the assembly stores it (any case, either separator) or its file name alone to the file to use, which may have another name (said in a warning) |
| `list_files` | only list the referenced files ([Missing files of an .iam import](#missing-files-of-an-iam-import)), nothing imported |
| `history` | each part with its design replayed (as `import_ipt` without `bodies_only`), not only its stored bodies: much longer and much more memory |
| `no_verify`, `no_fallback`, `no_compare`, `time_limit`, `hang_limit` | with `history`, each part's import, as for `import_ipt` |

The command's result: `file`, `occurrences` (placed) and `report`:
`format` (`iam`), `release`, `units`, `unit_code`; `occurrences` (counts:
`placed`, `suppressed`, `hidden`, `of_missing_files`, `not_placed`,
`without_file`, `without_placement`, `copied`, `not_rigid`: a placement
that is not finite or flattens space, placed at the origin); `parts`
(part files: `files`, `imported`, `missing`, `failed`,
`identity_confirmed`, `identity_differs`, `replayed`, `as_bodies`,
`copied_after_replay` (members of `as_bodies` whose only placements are
copies of replayed bodies); `without_geometry`: parts whose files hold
no bodies, `without_geometry_reported`: of them those an assembly's
translation report says something of, `bodies_not_found`: parts whose
result lists bodies not found); `history` (the option); `light_bulbs`
(totals over the replayed part definitions, each counted once regardless
of the number of occurrences; `sketches_shown` / `sketches_shown_in_file`
and `construction_shown` / `construction_shown_in_file`: of the items
whose light bulb the file tells, those shown after the import and those
the file shows, `differ_from_file`: those that differ; `copied` and
`copies_differ`: the parts' sketches and construction features copied
into the assembly's components, and of them those shown or hidden
otherwise than in the part); `assemblies` (sub-assembly files);
`resolution` (files per way they were found); `files` (each: `saved`,
`path`, `found` (`as saved`, `relative to the assembly`, `by the saved
path's tail`, `by name`, `as chosen`, `in a searched folder`,
`missing`), `found_by` (the same as a key: `saved`, `relative`, `tail`,
`folder_tree`, `chosen`, `searched`, `missing`), `search_path` (the
folder of `search_paths` it was found in), `kind`, `status`,
`identity`, `occurrences`, `component`, `translation` (what the
translation report of an assembly converted from another format says of
a part without geometry), and for parts `part`: the part import's
`bodies`, `solids`, `valid`, `not_built`, `history` (the part's design
was read), `outcome` (`replayed`: its design replayed and copied into
the component; `bodies`: placed without its design history),
`copied_after_replay` (true when only mirrored or scaled copies of
replayed geometry were placed, omitted otherwise), `reason` (why
`bodies`: the placements mirror or scale the part, `the stored bodies
chosen` without `history`, `the part has no design history`, `the replay
failed: <error>`, `the replay hung: <notes>`; null when replayed),
`items` (the replay's timeline items), `verified` (of them, those
checked against the part's history), `parameters` (made), `counts`
(items per outcome), `features`, `hangs` (the watchdog's notes),
`warnings` (how many), `units`, `material`, `geometry` (as
`import_ipt`'s), `light_bulbs` (as `import_ipt`'s, for replayed part
definitions), `seconds`); `display`, `boxes`, `centers` (each
`compared`, `agree`, `worst` in mm, `failures`); `pass` (every display
and range box check agrees); `occurrence_list` (each placed or
suppressed occurrence with its path name, `file` index, `occurrence`
uid, `grounded`, `hidden`, `copied`, `checks`); `warnings`; `seconds`.

Tests: `core/ipt` (`core.ipt`: the reader on assemblies made by
`mitcad_ipt::testassembly`), `core.model` (`add_component_copy`),
`cli.iam_files`, `cli.import_iam`, `cli.info_iam`
(a test project of those assemblies: a sub-assembly, parts found relative
to the assembly and by name, a missing one; hidden, grounded and
suppressed occurrences), `cli.import_iam_history_parts` and
`cli.import_iam_history_fallback` (with `history`: the parts' outcomes
and progress lines; `MITCAD_TEST_IAM_REPLAY_FAIL=<file name>` makes that
part's replay fail, for tests), `cli.import_iam_mirrored` and
`cli.info_iam_mirrored` (placements that mirror or scale a part and a
sub-assembly, copied where the file has them), `cli.import_iam_converted`
(an assembly converted from a building model:
parts without geometry, one its translation report says so of, and a part
whose result lists a body its B-rep record lacks), and
`iam.corpus`
([tools/cli/iam-corpus.cmake](../../../../tools/cli/iam-corpus.cmake),
every `.iam` under `MITCAD_IPT_CORPUS`).

#### Sub-assemblies nested deeply

The `.iam` import places sub-assemblies by recursion (`iam_import.rs`:
an occurrence makes its sub-assembly's component, which places that
sub-assembly's occurrences), down to 32 levels below the top
(`MAX_DEPTH`); a deeper sub-assembly is an empty component with the
warning `sub-assemblies nested too deeply`, and the import goes on. A
part met at the bottom is imported on top of every level's frames.

The import process runs its command on its main thread, whose stack is
1 MiB on Windows (8 MiB on Linux and macOS), too little for that depth.
So the assembly imports run on a thread with a stack of their own,
64 MiB (`core/ffi-imports/src/assembly_stack.rs`, `on_assembly_stack`), whatever
thread calls them, and the caller waits for it: `import_iam` and
`import_ipt` with an `.iam` file (the command and
`Document::import_iam`, the Missing Files listing included),
`locate_missing_file` (a located sub-assembly is placed by the same
recursion) and `import_sldprt` (a `.sldasm` assembly's sub-assemblies,
[.sldprt and .sldasm import](#sldprt-and-sldasm-import)). An import
started on that thread (a part's `.ipt` import, an assembly named by
`import_ipt`) runs there; each part's replay keeps its own thread with
the full import stack. When no thread with 64 MiB can be started, 16 and
then 8 MiB are tried, and when none can, the import runs on the caller's
thread. The depth limit, the reports, Stop, Cancel, the hang watchdog
and the listings' results are the same on whichever thread it runs.

Tests: `cli.import_iam_nested` and `cli.import_iam_nested_list_files`
([tools/cli/ctests/import-iam-nested.cmake](../../../../tools/cli/ctests/import-iam-nested.cmake):
a chain of 41 assemblies, `mitcad_ipt::testassembly::write_nested_assemblies`,
written by `cli.iam_files`, each placing the next and a part, imported
with the parts' design history and listed on a 1 MiB main-thread stack,
the shell's stack limit on Linux and macOS, the default on Windows: 33
levels placed, the one below with the warning, the part replayed at the
deepest level).

### Missing files of an .iam import

`core/ffi-imports/src/iam_import.rs`. `import_iam` with `list_files` imports
nothing and returns the referenced files (sub-assemblies found are
followed): `file`, `format`, `missing` (how many), `warnings` and
`files`, each with `saved`, `name`, `kind`, `found`, `found_by`, `path`,
`search_path`, `identity` and `occurrences` (the path names of those that
use it, at most 50). The application's Missing Files dialog asks for the
missing ones before the import (app/COMMANDS.md).

`{"cmd": "locate_missing_file", "component": "C3", "path": "part.ipt"}`
(or `"saved"`: the missing file's saved path or name instead of
`component`; with `history` and the part options of `import_iam`) fills
the empty component of a missing file from `path`, a part (its bodies or
replayed design) or an assembly (its occurrences placed in it), as the
import would have, and clears its mark: one undo step (`Locate Missing
File <name>`), taken back whole when it fails. Refused for a component
that is not marked, not empty, a file that is not there or of the other
kind. Result: `component`, `name`, `saved`, `file`, `kind`, `renamed`
(another name than the missing file), `part` (the part's summary as in
`files`), `occurrences` (counts), `files` and `missing` (an assembly's own
files), `warnings`. Like the import, it runs on the assembly import's
own stack ([Sub-assemblies nested deeply](#sub-assemblies-nested-deeply)),
and a file too large for the memory is refused ([An import that runs out
of memory](#an-import-that-runs-out-of-memory)).

Tests: `core.model.assembly` (`missing_file_tests`),
`cli.import_iam_list_files`, `cli.import_iam_search_paths`,
`cli.import_iam_files`, `cli.import_iam_locate`, `cli.info_iam_located`.

### IFC import

`{"cmd": "import_ifc", "path": "building.ifc", …}` (C++
`Document::command`, or `Document::import_ifc(path, json)` for the report
alone) imports an IFC building model: IFC2X3, IFC4 or IFC4X3, `.ifc` text
or an `.ifczip` archive. The reader is
[core/ifc](../../../ifc/README.md); the import `core/import-ifc/`
(generic over the kernel, tested on the mock kernel) and
`core/ffi-imports/src/ifc_import.rs`.

| Field | Meaning |
|---|---|
| `text` | `import_ifc` returns a readable report |
| `report_path` | also write the JSON report to this file |
| `openings` | cut the elements' openings (default true) |
| `occurrences` | rigid uses of a type's shape as occurrences of one component (default true; false copies the items into each element) |
| `memory_limit` | the most memory (MiB) the import may use before it stops; the process's limits otherwise |

- **Structure.** Each site, building, storey and facility (IFC4X3's
  bridges, roads, railways and their parts) is a component in its
  parent's, named after it and placed where the file places it; a
  storey's elevation is a fixed construction plane in its component
  (`<storey> level`), each grid axis a fixed construction axis in its
  grid's component (`<grid> <tag>`). Spaces, annotations, ports, the
  structural analysis model and virtual elements are not imported.
- **Elements.** Each element's `Body` representation (else `Facetation`,
  else another 3D one, else `Box`) comes into the component of the
  spatial element it is in (its container, its assembly's, its opening's
  element's), in one command of its own (`Document::add_features_with`):
  - swept solids and CSG as features: a sketch of the profile (in a frame
    of its own; parameterised profiles with their fillet radii as arcs)
    and an extrusion, a sweep along a fixed line for a slanted one
    (`orientation: parallel`), a revolve, ruled lofts for a tapered
    extrusion, a sketch of the directrix and a sweep for a profile swept
    along a planar curve, a pipe for a swept disk along a planar curve;
    blocks and cylinders are extruded rectangles and circles, cones and
    spheres revolutions;
  - booleans: the second operand cuts, joins or intersects the first's
    bodies as its feature's operation, or is built on its own and
    combined (`combine`); a half space is a rectangle on its plane
    extruded through all on the material's side (`cut`), a polygonally
    bounded one its polygon extruded from the plane on;
  - breps (faceted breps and surface models, advanced breps with their
    B-spline and elementary surfaces) as base features of the bodies the
    kernel builds from their faces (`Kernel::boundary_body`), solids where
    the shells close; face sets (triangulated and polygonal) as mesh
    bodies (`Kernel::triangle_body`); swept disks along a curve that is
    not planar as the kernel's pipe, a base feature;
  - its openings (IfcRelVoidsElement) are cut from its solid bodies with
    their own shapes (as tools of the same kinds); mesh bodies are not
    cut.
- **Types.** A representation map that an element uses with a rigid
  transform, when the element has no openings, is one component (named
  after its type), built once; each such use is an occurrence of it.
  Other uses copy the map's items into the element, moved by the
  transform: a scale or a mirror is applied to the items themselves (a
  profile's curves under a non-uniform scale become ellipses or rational
  B-splines; revolutions and curved faces of breps take uniform ones only).
- **Names and appearances.** An element's bodies are named `<name>
  <GlobalId>` (then ` (2)`, …); a surface style's colour (the item's, else
  the element's material's) is a document appearance, made once per
  colour and transparency.
- **Units.** Lengths become millimetres and angles radians; an empty
  document takes the file's length unit (`mm`, `cm`, `m`, `ft`, `in`).
- **The report** has a line for every product of the file: `parametric`
  (every item as features), `stored` (breps), `mesh`, `mixed`,
  `occurrence`, `partial` (some items did not build), `component`,
  `axes`, `cut` (an opening), `not_imported` (with why) or `failed`. Each
  element's bodies' volume (closed meshes' measured from their triangles)
  is compared with the file's element quantities (`NetVolume` where
  openings were cut, else `GrossVolume`; within 1e-3 relative they
  agree). What did not build stays on the timeline as an import note on
  the element's first feature, or a suppressed placeholder when nothing
  of it was built ([The import's outcomes on the
  timeline](#the-imports-outcomes-on-the-timeline)).
- **Memory.** The import process's memory guard stops the import before
  the next element when the process is low on memory; the remaining
  elements are reported as not imported, the reason in the report's
  `low_memory`.

One undo step (`Import building.ifc`); a job does not cancel it.

The command's result: `file`, `products`, `bodies` and `report`:
`format` (`ifc`), `file`, `schema` (`IFC2X3`, `IFC4`, `IFC4X3`),
`schema_name`, `view_definition`, `originating_system`, `project`,
`length_unit`, `angle_unit`, `units` (the document's units when set),
`products` (each: `id`, `global_id`, `kind`, `class`, `name`,
`outcome`, `component`, `bodies`, `occurrences`, `features`,
`parametric` and `stored` (item kinds), `volume`, `quantity`,
`quantity_difference`, `notes`), `outcomes` (products per outcome),
`maps` (each: `map`, `name`, `component`, `occurrences`, `bodies`,
`volume`, `notes`), `components`, `storey_planes`, `grid_axes`,
`appearances`, `features`, `bodies`, `quantities` (`compared`, `agree`,
`worst`, `differ`), `total_volume` (mm³, each map's bodies counted once
per occurrence), `warnings`, `low_memory`, `seconds`, `read_seconds`,
`instances`, `left_out_instances`, `text_report`.

Tests: `core.ifc` (the reader), `core.import` (`ifc::`: the test building
on the mock kernel, every product's outcome), `core.model`
(`add_features_with`), `cli.ifc_file`, `cli.import_ifc`
(the test building with OCCT: volumes, the opening cut, the window type's
occurrences), and `ifc.corpus`
([tools/cli/ifc-corpus.cmake](../../../../tools/cli/ifc-corpus.cmake),
every `.ifc` of `MITCAD_IFC_CORPUS`; faceted twins compared by volume).

### .rvt import

`{"cmd": "import_rvt", "path": "project.rvt", …}` (C++ `Document::command`,
or `Document::import_rvt(path, json)` for the report alone) imports an
`.rvt` project's building elements (`core/ffi-imports/src/rvt_import.rs` and
`mitcad_import_rvt`; the reader is [core/rvt](../../../rvt/README.md)).
`.rte` templates likewise; an `.rfa` family (or `.rft` template) opens
with its metadata and report only: its forms are not imported.

| Field | Meaning |
|---|---|
| `text` | `import_rvt` returns a readable report |
| `report_path` | also write the JSON report to this file |
| `report_only` | read and report; import no elements |
| `reference_ifc` | the IFC export of the same project to check the features (and meshes) against, whose bodies stand in for elements without geometry, and whose openings cut the inserts without a cut tool of their own |
| `no_reference_ifc` | do not take an IFC export next to the project as the reference |
| `link_files` | linked models' files by the links' file names (`{"linked.rvt": "C:/…/linked.rvt"}`; the application's file dialogs) |
| `link_folder` | a folder to look for linked models in, besides the project's |
| `list_links` | only list the links and where their files are: `{"links": [{"id", "file", "stored_path", "found"}]}` (the project's elements are read without the geometry the file keeps; the application lists them once) |
| `mesh_only` | every element as its mesh or box, no features |
| `elements` | only these elements (ids; to check a few elements of a large project), the others left out |
| `threads` | the threads the elements' features are evaluated on; 0, the default: the machine's, at most 8. The design and the report are the same with any number |

#### Levels, grids and the elements' levels

One component per level (named as the level, lowest first; a component
`Elements` for elements of a file without levels), each with a
construction plane `<level> level` at the level's elevation. The grids
are construction axes of the root component (`Grid <name>`); an arc grid
is a sketch of its arc. An element's level is the one its records name
(its associated level, a level field, a level its records hold, a level
parameter, its host's); one that names none goes on the highest level at
or below its box (counted as `by_elevation`). Lengths in feet become
millimetres.

#### Elements built as features

- **Walls, floors (and pads), roofs, columns, beams and monolithic stair
  runs** are rebuilt from their parameters as features of their level's
  component, each element planned on its own
  (`mitcad_import_rvt::plan`): a sketch and an extrusion (a wall's
  footprint with its ends where its joins put them; a floor's boundary
  loops down from its top; a roof's footprint or extrusion profile under
  its slopes' planes; a column's or beam's section, rectangular, round,
  I, L, U or hollow, along its axis; a run's steps down to its support),
  with the cuts of the inserts it hosts (doors and windows: their type's
  cut loops) and of the elements whose geometry cuts it. Their bodies are
  named `Family:Type:Id` and take the appearance of their material (a
  layered type's exterior layer's, a family type's first).
- **Also built as features**
  ([core/rvt](../../../rvt/README.md#curtain-walls-railings-stairs-sweeps-mitcad333-mitcad340)):
  ceilings like floors (their boundary loops between their two horizontal
  reference faces, else down by their type's width); curtain panels (a
  system panel's cell extruded by its thickness) and mullions (a
  rectangular, corner or custom profile along the mullion's path; a
  trimmed mullion's ends cut along its symbol's stored end faces); stair
  runs of treads and risers (spiral ones about their centre) and
  landings; wall sweeps, slab edges, fascias, gutters and rails (their
  profile family's profile along their path, a body per line; a spiral
  rail along a fixed helix; a wall sweep's ends mitred where its returns
  turn and where it meets another sweep, and cut by the sweeps joined to
  cut it). A curtain wall and a railing whose geometry is their parts'
  have no body of their own (`outcome` `parts`; counted in
  `curtain_walls`, `railings`); the balusters and posts come in as family
  instances.
- **Batches.** The elements' features are added in batches of 64
  elements per command; an element whose features fail or disagree with
  their check is left out of its batch (undone) and comes in as a mesh or
  box ([below](#elements-as-meshes-and-boxes)), the reason on its report
  line.
- **Checks.** Each element built is checked: against the IFC export
  given as `reference_ifc`, or found next to the project as `<name>.ifc`
  (unless `no_reference_ifc`), by its GlobalId (which the import derives
  from the element's creation episode): its volume within 1 % and its box
  within 5 mm of the export's solid; else against its stored box (its
  body within 5 mm of it).

#### Walls attached to roofs and floors

A wall whose top (or base) is attached to a roof, floor, ceiling or
reference plane follows that element's lower (or upper) surface, below
or above its own top (or base): its prism runs from its base to above
the surface, and the half spaces above the surface's planes are cut away
(a roof's slopes: above each slope's lower plane; a base below its one
plane), its line noting `its top follows roof 44's lower surface (2
slopes)`. The cut is fixed: the features do not follow the roof when it
is changed later. An attachment the import cannot apply (a face roof's
surface, several elements of different heights, a sloped roof whose
footprint does not cover the wall, a base on several slopes) leaves the
wall at its own height and its line names it (`its top's attachment to …
is not applied: …`). An attached wall checked against its stored box is
checked both ways there in height (its top must reach the box's, not
only lie within it).

#### Openings in walls

Every insert that opens a wall (the inserts whose cut the wall takes,
the doors and windows it hosts, the other elements it hosts whose types
have cut loops or void geometry) cuts it by its type's cut loops, else by
its type's void geometry (its family's void forms as faceted bodies at
the instance's transform), else by the IFC export's opening its GlobalId
fills when the export is the reference (`reference_ifc`, or found next
to the project; `mitcad_import_rvt::reference_openings`); a rectangular
wall opening cuts its rectangle through the wall. An opening without a
tool is named on the wall's line (`insert 47 is not cut: …`); a wall that
comes in as the geometry the file keeps or the reference's body holds
its openings, as a saved mesh or a box it does not. The report counts
them (and its text summary: `walls' openings: N cut, M missing (…)`):
`openings_cut`, `openings_missing` (by reason) and
`openings_missing_lines` (`insert 47 in wall 31: …`), and the insert's
own line says it (`its opening in wall 31 is not cut: …`). Elements a
wall hosts that cut nothing (trims) are counted on its line.

#### Elements as meshes and boxes

Every other element (family instances: doors, windows, furniture,
curtain panels and mullions, …; curtain walls, railings, stairs of
parts, wall sweeps, slab edges, sections of no known kind, …), and every
element with `mesh_only` or whose features fail, is a body of its
level's base feature `<level> elements`, from the first of these that
gives one:

1. a mesh of the geometry the file keeps of it (the B-reps of its
   partition's geometry chain: its own bodies and the types it places
   at their transforms,
   [core/rvt](../../../rvt/README.md#the-geometry-mitcad333)), when it
   agrees with the reference's solid of its GlobalId (its box within
   5 mm, a closed mesh's volume within 1 %) or else lies within its
   stored box (but for a tenth of the box's largest extent);
2. the reference's bodies of its GlobalId (the IFC export's);
3. the triangle mesh its record saves;
4. its box: a family type's box at the instance's transform (when it
   agrees with the element's own box within 0.01 ft), else the element's
   box in model coordinates. A box is **hidden** (its body's visibility
   off; showing it shows it) unless the element is structural: of a kind
   built as features but curtain panels and mullions (walls, floors,
   roofs, ceilings, stair runs, landings, columns, beams, sweeps, slab
   edges, rails; by class or category).

Its report line says which, and a box's line why the others gave
nothing. Each base feature gets an import note (the timeline's yellow
badge, [The import's outcomes on the
timeline](#the-imports-outcomes-on-the-timeline)): how many meshes and
boxes (and how many boxes hidden), and that the report says why each one
is not built.

#### Groups, linked models and what is left out

- **Groups**: the members of a placed group (`ElementGroup`) that it
  places where they are come in as any element; members of a group's
  definition placed nowhere stay out, and a member placed elsewhere comes
  in there too, as the mesh of its geometry moved by the group's
  transform (`group_copies`), on the group's level.
- **Links**: each linked model (an `RvtLinkInstance`) is a component of
  the root, `<file> : <instance>`, placed by the instance's transform; the
  linked file (found by its name in `link_files`, else next to the
  project, at the relative path the project stores, or in `link_folder`)
  comes in there the same way (its own links are not followed). The name
  and path come from the project, so only a bare file name is looked for
  and a stored path only below the project's folder (no root, drive or
  `..`). A link not found leaves its component empty, the report naming
  it. A linked IFC model (a link whose file is an `.ifc`) comes in from
  its cached model (`<name>.ifc.RVT`) when found, else from the IFC file
  by the IFC import into its component. The application asks for the
  missing files (`list_links`); the command line never does.
- **Left out**, counted by reason (`left_out`): types, view-specific
  elements (annotations), members of groups' definitions that no placed
  group places where they are, placed groups themselves, elements without
  a box or mesh, elements of categories that are no building elements
  (levels, grids, rooms, lines, views, materials, …), elements without
  records.
- **Memory**: the memory guard watches the reading and the building:
  when the process runs low on memory the remaining elements are left out
  (`memory_low`) and a warning says so.

One undo step (`Import project.rvt`). A job does not cancel it.

#### The .rvt import's result

The command's result: `file`, `design` (the family's name, else the
file's), `bodies` and `report`: `format` (`rvt` or `rfa`), `kind`
(`project`, `family`), `release` and `build` (from `BasicFileInfo`),
`family` and `family_categories` (a family's `PartAtom`),
`external_files` (linked models and other files by name: `name`, `kind`,
`element`), `preview` (`bytes`, `size`), `schema` (`classes`,
`id_width`, `unknown_encodings`), `elements` (`declared`,
`with_records`, `walked`, `read_in_part`, `not_read`), `levels` (`id`,
`name`, `elevation` mm), `materials` (count), `import` (projects:
`levels` with `id`, `name`, `elevation`, `component`, `feature`, `link`,
`features`, `bodies`, `meshes`, `boxes`; `features` and `built` (elements
built as features, by kind), `fallbacks` (elements of those kinds that
came in as meshes or boxes), `reference`, `reference_agree` (the
reference's solids agreed with, by IFC class) and `reference_unmatched`
(its walls, slabs, roofs, columns, beams and members no feature agrees
with, and why), `bodies`, `meshes`, `oriented_boxes`, `boxes`,
`level_planes`, `grid_axes`, `grid_arcs`, `appearances`, `links` (`id`,
`file`, `found`, `component`, `elements`, `note`), `categories`,
`left_out`, `by_elevation`, `not_built`, `memory_low`, `warnings`, and
`geometry_meshes` and `geometry_triangles` (meshes of the geometry the
file keeps), `reference_bodies`, `hidden_boxes`, `curtain_walls`,
`railings`, `group_copies`, `openings_cut`, `openings_missing`,
`openings_missing_lines`, `times` (where the import's time went: the
seconds of each step it went through, by the step's name: `read`,
`reference`, `linked_models`, `levels_and_grids`, `plans`,
`kept_geometry`, `prepared_items`, `feature_batches` and of it
`feature_evaluation` (summed over the threads, so it may be more than
the batches took), `checks`, `results`, `fallbacks`, `group_copies`,
`base_features`, `properties`, `links`; `mitcad_import_rvt::TIME_STEPS`
says what each holds; `rvt.corpus` prints them, and the application logs
them with its import process's other parts, `Import times of <file>: …`),
and `elements`: a line
per element (`id`, `link`, `global_id`, `kind`, `category`, `name`,
`level`, `outcome` (`features`, `mesh`, `reference body`, `box`,
`parts`, `not built`), `features`, `bodies`, `volume`, `checked_against`,
`reference_volume`, `volume_difference`, `box_difference`, `hidden`,
`notes`)), `warnings` and `seconds`.

Tests: `core/rvt` (`core.rvt`, no OCCT; its corpus test reads
`MITCAD_RVT_CORPUS`), `core/import-rvt/src` (mock kernel: the reader's
building test project's walls, floor, grid, link and its chair's hidden
box; the mesh of a placed type's B-rep; the house variant of the project
with a gable roof over a wall attached to it, its top under both slopes,
a door's opening and a window type that cannot cut, counted in the
report), `core.exchange` (`core/tests/test_exchange.cpp`),
`cli.import_rvt_building`,
`rvt.corpus` (`MITCAD_RVT_CORPUS`, with `MITCAD_IFC_CORPUS` the IFC
export of the MIT-licensed project: every wall, slab and column agreed
with; and a link) and `tools/ui-rvt-import-test.sh`.

### .solidcraft import

`{"cmd": "import_solidcraft", "path": "design.solidcraft"}` (a document
command of the bridge, like `import_fcstd`; `mitcad-cli import-solidcraft`,
File › Open and Import, the headless MCP server's `document_open`) brings a
SolidCraft design in with its history (`core/solidcraft` reads it,
`mitcad_import::solidcraft` maps it, `core/ffi-imports/src/solidcraft_import.rs`).
Options:

| Option | Meaning |
|---|---|
| `text` | the report as text (the bridge's `import_solidcraft`) |
| `report_path` | also write the JSON report there |
| `expected` | a JSON file of values to check against: `body_count`, `total.volume_mm3`, `bbox`, `bodies[]` (by name: `volume_mm3`, `area_mm2` (a surface body's), `bbox`, `appearance` (the name of its own appearance, null for none)), `timeline[].name`, `params[].name`, `sketches[]` (`curves`, `constraints`, `dimensions`), `parametric` (at least so many), `links` (the motion links that came in, exactly), `valid` (`true`: every body valid by the geometry kernel's checker, measured only then), `appearances[]` (an appearance the file's colours made, by its `color` bytes and where given its `name`, `opacity`, `bodies` and number of `faces`) and `appearance_count`; SolidCraft's own `solidcraft-cli eval` output is such a file. Volumes within `volume_tolerance` (relative, 1e-3), boxes within `bbox_tolerance` (0.01 mm); every placed body counts unless `"scope": "root"` |
| `set_parameters` | `{"name": "expression"}`: parameters (the design's names) changed after the import, before the report measures the bodies |

The result has `file`, `design`, `format` (`solidcraft`), `items`,
`bodies`, `counts` (features `parametric`, `partial`, `unmapped`,
`failed`, `skipped`) and `report`: per feature its id, name, kind,
outcome, the MitCad features it became and notes; the parameters (the
design's expression and MitCad's, a renamed one's MitCad name); the
sketches with their points, curves and constraint and dimension counts
(the file's and those that came in) and what was left out; the joints;
the motion links (`links`: per link its number, name, coupling, outcome,
feature and notes); the bodies measured (volume, area, world box per
placed body; `valid` when `expected` asks for it; `appearance`, the name
of its own appearance); the appearances the file's colours made
(`appearances`: per appearance its `name`, `color` bytes, `opacity`,
`bodies` and number of `faces`); the kinds without a MitCad counterpart
with their counts; notes; and `check` with `expected`.

- Files: `.sc` (the extension SolidCraft saves designs with),
  `.solidcraft` and the legacy `.solvecraft`, in any case. Other programs
  use `.sc` too, so a `.sc` file is read only when its JSON's top-level
  `format` (within its first 64 KiB) starts with `solidcraft/` (or the
  legacy `solvecraft/`), or when it is a design container; any other is
  refused with "Not a SolidCraft design: …" and the reason (not a JSON
  object, no `format` key, another format, a SolidCraft drawing, a zip
  that is no design container), before anything is imported. File ›
  Open, Import, drag and drop and the system's open refuse it so before
  the import starts (the bridge's `solidcraft_file_check`).
- Formats: any `solidcraft/N` (or the legacy `solvecraft/N`) up to 102
  (SolidCraft 0.73.0's), and a design saved while changes were pending
  (`format_pending`); upgraded first by SolidCraft's own steps
  (`third_party/solidcraft`). A design a newer SolidCraft saved
  (a format past 102, or changes this import does not know) opens with a
  warning that names its format and says features may build differently
  (the first warning of `notices`, and the report's `newer`: `format`,
  `reads_up_to`, `unknown_changes`, `left_out`, `warning`): what the
  import reads comes in, features it cannot read are placeholders with
  the reason, and sections and parameters it cannot read are left out and
  named. A SolidCraft drawing (`solidcraft-drawing/N`) is refused with a
  message saying so. The container (`solidcraft-container/1`: a zip of
  `container.json`, `document.json` and `blobs/`) is read with its STEP
  and mesh blobs.
- Parameters: user parameters, the model parameters of sketch dimensions
  and each feature input's parameter keep their names (a name MitCad
  reserves gets `_` appended) and their expressions in MitCad's language
  (`mitcad_solidcraft::expr`: SolidCraft's juxtaposed products, units as
  values, a number and its unit as one (`w / 10 mm`), feet with inches,
  mixed numbers and decimal commas, `pi`, `log10`, `hypot`, `mod`, its
  signum `sign`, its hyperbolic functions of plain numbers, and `floor`,
  `ceil`, `round` and `trunc` in the file's unit translated). A
  dimension's or input's
  parameter is its slot's (`d3 = height`), owned by the MitCad feature;
  where MitCad's slot is a function of the file's value (a cylinder's
  diameter of its radius, a symmetric revolve's half angle) the file's
  parameter is a user parameter and the slot that function of it. Slots
  the file does not name get names of the import's own (`d<n>` past the
  file's), so that MitCad's names never collide with the file's.
- Positions: a position, origin, anchor or axis given by expressions
  follows its parameters (a primitive's corner, base or centre, a hole's
  point, a plane's origin, a joint's origin and the rest), through the
  feature's own values or hidden construction geometry; one given by plain
  numbers stays numbers. Holes, cylinders and cones placed by distances
  from edges keep the edges and the distances. The few places that stay
  fixed have a note
  ([which](../../../import-solidcraft/docs/solidcraft.md#positions-that-follow-their-parameters)).
- References: a face or edge is found by SolidCraft's persistent name
  where the import translates it (extrusion caps by their height over the
  sketch, sides by their sketch curve, box and cylinder faces, roundings
  and bevels, shell insides, pattern copies, a removed face's rim), the
  pick choosing among the faces the name means; else at the pick point
  (within 0.05 mm). Bodies by the file's names: a feature's new bodies are
  named as SolidCraft names them, the pieces a cut or split leaves
  `<name> (k)`, ordered so that the picks later features make on them by
  name lie on them.
- 3D curves and frame members: a sketch's 3D curves are a
  `spatial_sketch` on the component's XY plane (the sketch itself when it
  has nothing else, else `<name> 3D` after it), ends that meet one point,
  format 58's 3D relations and dimensions its `sketch3d` relations and
  dimensions, the curves of a design of an earlier format fixed where the
  file has them; a frame member is one `pipe` per line (a round bar or
  tube along its centre, the diameter and wall the file's inputs) or per
  line a construction plane `along_path` at the line's start, the section
  sketched on it in the member's frame and a `sweep` along the line, its
  body named as the file names it
  ([details](../../../import-solidcraft/docs/solidcraft.md#3d-curves-and-frame-members-mitcad2157)).
- Colours: the file's `appearances` of bodies (by name), faces (a point
  on the face) and components become document appearances, one per
  colour and opacity, named by the file's name of the look (SolidCraft's
  `Custom` by its colour, `Custom(204,51,51)` or
  `Custom(210,226,240,0.35)`, as SolidCraft names a colour without a
  name; a name a library or document appearance has gets ` (2)`). A body
  gets its own look, else its component's (the bodies the component owns
  itself); a face its own at the file's point (the body's face nearest
  it, within 5 % of the body's size), by MitCad's topological name. A
  body the file gives no look keeps MitCad's (the file stores no default
  colour). Physical materials (`materials`, `user_materials`) are not
  mapped. Colours of bodies that did not come in and faces not found are
  named in the report's notes. Part of the import's undo step.
- What maps to what:
  [core/import-solidcraft/docs/solidcraft.md](../../../import-solidcraft/docs/solidcraft.md#solidcraft-import).
  Unmapped kinds and failed features become suppressed `placeholder`
  features with the reason as their import note ([The import's outcomes
  on the timeline](#the-imports-outcomes-on-the-timeline)).

#### Offset outlines in SolidCraft sketches

A sketch's offsets come in as `offsets` records of the sketch
definition, their distance the file's parameter. An offset outline whose
corner roles the file lists (`topology`, none retired) is read as an
offset like any other, so a closed outline of lines and arcs offset
around a shape is an `offsets` record whose `results` are the roles'
curves; an outline that lost a corner arc at its distance stays left out
with the reason. A feature's profile selected by an offset's outline
(`offset_boundaries`) is the sketch region that outline bounds (the
smallest region whose outer loop holds all its curves). A sketch that
the solver refuses with its offset records is made again with the
offsets left out and the rest of its relations kept, the reason in its
record. What maps to what: `core/import-solidcraft/docs/solidcraft.md`
(Sketch offsets). Code: `core/import-solidcraft/src/sketch_offsets.rs`,
`sketch.rs` (`profiles`, the retry in `sketch`).

Tests: `core.solidcraft` (the reader, formats and upgrades, the container;
`tests/read/sc_extension.rs`: other programs' `.sc` files refused),
`core.import-solidcraft` (`src/frames_tests.rs`: 3D curves,
3D relations and a parameter, linked pieces, pipes and sweeps of frame
members on the mock kernel; `src/appearances_tests.rs`: body, face and
component colours as appearances, a design without colours, the undo
step and the check; `sketch_offsets_tests` in
`core/import-solidcraft/src/`: offset outlines), `core.import`
(`solidcraft::tests`, mock kernel), `cli.import_solidcraft`
(`tools/cli/solidcraft-test.cmake`: the hand-written test designs of
`core/solidcraft/tests/designs` against their worked-out values, a
parameter change (also the rail of `frame-members` moved by its 3D
line's length), the container, the MCP open), `solidcraft.designs` (the
design `core/solidcraft/tests/designs/sketch-offset-band.solidcraft.json`
among them), `solidcraft.corpus` (`MITCAD_SOLIDCRAFT_CORPUS`),
`cli.solidcraft_pipe_network_reported`
(`tools/cli/solidcraft-pipe-network-reported-test.cmake`: a user's
reduced pipe network under `MITCAD_MITCAD_REPORTED`, its 3D sketches,
one pipe per line of the file's diameters and walls, every feature
parametric and every body valid; skipped without the file) and
`tools/ui-import-formats-test.sh`.

### .dwg import

`{"cmd": "import_dwg", "path": "drawing.dwg", …}` (C++ `Document::command`,
or `Document::import_dwg(path, json)` for the report alone) imports a
`.dwg` drawing's 3D content, R13 to R2018 (`core/ffi-imports/src/dwg_import.rs`;
the reader is [core/dwg](../../../dwg/README.md)). Bodies only: a drawing
keeps no history.

- **Bodies:** 3D solids, bodies, regions and surfaces with B-rep data,
  each converted by the `.f3d` reader's ASM code and built by the B-rep
  builder of the imports (one body per body of the record); 3D faces as
  one mesh body per block, layer and colour; polyface, polygon and
  subdivision meshes (the control mesh) as a mesh body each, a face with
  an inward corner cut into triangles inside itself. Coordinates
  are drawing units scaled to millimetres (`$INSUNITS`; none: millimetres
  assumed, with a warning).
- **Components:** each named block with 3D content (in itself or its
  inserts) is a component named as the block, placed by an occurrence
  per insert (`MINSERT`: per cell), nested blocks in their blocks.
  Anonymous blocks, and inserts whose transform is not rigid (a scale or
  a mirror), are copied into the inserting component, the bodies moved by
  the transform (`Kernel::transform_shape`). A block that inserts itself
  is left out there with a warning.
- **Features:** the bodies of a component on one layer are one base
  feature named `Layer <name>` (in a component `<component> layer
  <name>`, so that each has a name of its own), source `<file>, layer
  <name>`; bodies are named `Solid n`, `Mesh n` (the block's name when a
  component has one body) and coloured by the entity, its layer or the
  inserting entity (`BYBLOCK`; a block placed more than once takes its
  first insert's, a shown one before a hidden one). A block's content on
  layer `0` takes the colour of its insert's layer in the same way. The
  drawing's units become the document's when it was empty. One undo step.
- **Hidden content:** what the drawing does not show comes in hidden:
  bodies that are invisible or on a layer that is off or frozen, and the
  occurrences of inserts that are invisible or on a frozen layer. A block's
  content on layer `0` has the state of its insert's layer: where that is
  off, the occurrence is hidden, not the shared body. When the block also
  has content on layers that are on, that content stays shown: such inserts
  place a second component of the block (`Frame (1)`), in which only the
  bodies on layer `0` are hidden.
- **Options:** `text` (the report as text), `report_path`, `expect` (data
  sheet values checked: `length_mm` the side of the bodies' box nearest
  to it, `chord_distance_mm` with `tube_diameter_mm` the nearest of the
  other sides, `tube_diameter_mm` and `tube_wall_mm` cylindrical faces of
  the outer and inner diameter, `mass_kg` the solids' volume times
  `density_kg_m3` (2700), `volume_mm3` the solids' volume, `solids`,
  `components`). Besides these, the checks are that every body built and
  is valid, every 3D entity was taken, a drawing with 3D entities gave
  bodies, and the bodies lie within the drawing's extents (when it has
  them: extents never computed are stored empty).
- **Report** (`report`): `version`, `units`, `drawing_units`, `unit_mm`,
  `units_assumed`, `extents` (`$EXTMIN`/`$EXTMAX`, mm), `bounds` (every
  placed body's box), `entities` and `taken` (by type), `left_out` (`type`,
  `count`, `why`: 2D entities, wires, entities without B-rep data, ...),
  `paper_space`, `objects`, `objects_failed`, `components` (`name`,
  `bodies`, `occurrences`, `placed` in all), `copied_inserts`, `bodies`,
  `solids`, `meshes`, `valid`, `hidden_bodies` and
  `hidden_occurrences` (hidden on their own, not by what they are in),
  `solid_volume` (mm³, every placement),
  `cylinder_diameters`, `not_built`, `records` (each B-rep record's form:
  text, binary or binary from the data storage, and ASM version),
  `checks` (every body built and valid, the bounds within the extents,
  the `expect` values) and `pass`, `warnings`. The command's result:
  `file`, `bodies`, `components`, `report`.

Tests: `core.dwg` (the reader on drawings its tests write in every
version: header variables, classes, objects, data storage, both forms of
the B-rep record, the plan of components), `cli.import_dwg_<version>`
(the test drawing through OCCT), `cli.import_dwg_hidden_6300` (the
hidden bodies and occurrences of layers that are off or frozen, invisible
entities and layer `0` in blocks) and `dwg.corpus` (`MITCAD_DWG_CORPUS`).

### .3dm import

`{"cmd": "import_3dm", "path": "model.3dm", …}` (C++ `Document::command`,
or `Document::import_3dm(path, json)` for the report alone) imports a
`.3dm` model of format versions 5 to 8 (`core/ffi-imports/src/import_3dm.rs`; the
reader is [core/3dm](../../../3dm/README.md)). Bodies only: a `.3dm`
model keeps no feature history; a SubD object becomes an editable Form
feature (below).

- **Bodies:** B-reps (polysurfaces and surfaces, which the format saves
  as B-reps of one face), extrusions (each segment of a profile a side
  face, the caps where the extrusion has them) and untrimmed NURBS and
  plane surfaces, converted to the neutral B-rep model of the imports and
  built by its B-rep builder; meshes as mesh bodies. A B-rep that cannot
  be built comes in as the render mesh saved with it where it has one,
  with a warning (`render_mesh_fallbacks`). Coordinates are the model's
  units scaled to millimetres (no unit: millimetres assumed).
- **Components:** each block is a component named as the block, placed by
  an occurrence per instance; nested blocks in their blocks. An instance
  whose transform is not rigid (a scale or a mirror) is copied into the
  component that holds it, the bodies moved by the transform
  (`Kernel::transform_shape`). Block definitions are read from files of
  format version 6 and later; in older files their instances are left out
  with a warning. An instance of a block inside that block (directly or
  through other blocks) is left out (`a block placed inside itself`), and
  copies stop at 10,000 instances and 100,000 bodies.
- **Features:** the bodies of a component on one layer are one base
  feature named `Layer <path>` (`Parent::Child`; in a component
  `<component> layer <path>`), source `<file>, layer <path>`; a body is
  named after its object, else `Solid n`, `Surface n` or `Mesh n`, and
  coloured by its object's display colour (its own, its layer's, or for
  a block's geometry the instance's); black, the format's default, leaves
  the body MitCad's colour. The model's unit becomes the document's when
  it was empty and MitCad has it (mm, cm, m, in, ft). One undo step.
- **SubD objects:** each becomes a
  [Form](sweeps-surfaces.md#form)
  feature in the component that holds it, named after the object (`Form1`
  … where it has no name or the name is taken), its body named so too.
  Its cage is the SubD's control net (level 0) in mm: the vertices and
  faces with the file's own ids (1, 2, … where they are not all usable),
  each face turned to run counter-clockwise seen from outside (a closed
  net's faces out of it), the creased edges creases sharp for good, a
  smooth edge with a sharpness (format version 8) a crease of that
  sharpness (the mean of its ends' where it changes along the edge, with
  a warning), the corner vertices corners. Vertices on no face are left
  out with a warning. A net that makes no cage (an edge of three faces, a
  one-sided surface, a face that does not go round its edges in order) is
  in `not_built` with why. Not carried: the file's symmetry (the cage holds
  both halves, without a symmetry plane), the subdivided levels, texture,
  material and colour per face, and the format's own sector rules at
  creases and corners (the Form's surface is MitCad's Catmull-Clark limit
  surface of the cage). An instance that scales or mirrors a block moves a
  copy of the cage with it. The Form is edited with the `form.*` commands
  like any other.
- **Left out:** hidden objects and objects on hidden layers, curves,
  points, annotations and other classes that are not solids, surfaces or
  meshes (left out by design: `design` true, no notice) and objects that
  could not be read (a warning each kind). A file the reader refuses (not
  a `.3dm` file, a version before 2) is an error; a damaged object is left
  out as not read, the rest of the file imported.
- **Options:** `text` (the report as text), `report_path`.
- **Report** (`report`): `format` (`3dm`), `version` (the archive's: 50,
  60, 70, 80), `application`, `units` (the document's, when set),
  `file_units`, `unit_mm`, `units_assumed`, `tolerance` (the model's
  absolute tolerance, its units), `layers`, `objects` and `taken` (by
  kind), `left_out` (`type`, `count`, `why`, `design`), `components`
  (`name`, `bodies`, `occurrences`, `placed`, `component`),
  `copied_instances`, `bodies`, `solids`, `meshes`, `valid`,
  `solid_volume` (mm³, each body once), `render_mesh_fallbacks`,
  `not_built` (`source`, `error`, and for agents `object`: the object's
  index in the file; a SubD whose net makes no cage, or whose Form fails,
  is one), `forms` (each SubD's Form: `name`, `uid`, `source`, `object`,
  `component`, the cage's `vertices`, `faces`, `creases`, `corners`,
  `closed`, `built`), `checks` (every body built and valid, every solid,
  surface and mesh taken) and `pass`, `warnings`, `warning_details`,
  `notices`. The command's result: `file`, `bodies`, `components`,
  `notices`, `report`.
- **Words, not places** (docs/ui-conventions.md, "What a message says"):
  `warnings`, `not_built`'s `source` and `error` and the error of a file
  that cannot be read say what is wrong in words and name an object by
  its name, block and layer ("the object \"Bracket\" in the block Bolt
  on the layer Parts cannot be read: the data ends early", "an object on
  the layer Parts …"; a SubD's notes `the Form of the object …: …`),
  whole messages the interface translates, its kind said by the message
  where it matters, never by its index in the file, a byte offset, a
  typecode or a class id. Those are for agents: `warning_details` gives
  each warning with its `detail` ("object 17 (B-rep): the data ends early
  (8 bytes needed at offset 4096, 2 left)"), `not_built` its `object`,
  and the log (the import process's standard error, `import: .3dm: …`)
  the same.

Tests: `core.3dm` (the reader and the conversion on its test models, cut
short and damaged; the models of `MITCAD_3DM_CORPUS` read and converted),
`cli.import_3dm` (the sample model through OCCT),
`cli.import_3dm_block_in_itself`, `3dm.corpus` (the models an
`index.tsv` under `MITCAD_3DM_CORPUS` lists, through OCCT; its SubD model
written by the format's own application imports as an editable Form with
the file's cage), `cli.import_3dm_subd` (a SubD cube of the
test writer as an editable Form).

### glTF import

`{"cmd": "import_file", "path": "robot.glb"}` imports a glTF 2.0 file:
the binary form (`.glb`) or the JSON form (`.gltf`), its buffers and
images embedded (data URIs, the binary chunk) or in files beside it. The
model reads it itself ([core/gltf](../../../gltf/README.md),
`core/model/src/exchange/gltf_import.rs`) and makes mesh bodies with the
kernel's `triangle_body` (`textured_triangle_body` for a mesh with
texture coordinates); no history.

- **Components:** a node with children is a component named after the
  node (else its mesh's name, else `Node <n>`), placed by an occurrence
  with the node's placement; its mesh and its children go into it. Nodes
  whose subtrees are the same (names, meshes and placements) are one
  component with an occurrence each, as MitCad's export writes a
  component placed twice. A node whose placement scales, shears or
  mirrors is no component: its meshes and its children's come in moved
  into place in the component that holds it (a warning says so). A scene
  of one root node with children and no mesh is the design itself: its
  children come in straight into the component imported into, its
  placement moved into theirs (a writer's turn of the axes, MitCad's own
  root).
- **Bodies:** a node with a mesh is a mesh body named after the node in
  the component that holds it, its placement moved into the triangles; a
  mesh of several materials is a body per material (`<node> (<material>)`).
  Corners at the same point are one vertex (writers split them where
  texture coordinates or normals differ); a mirrored placement turns the
  triangles so that they face out. Each component's bodies are one base
  feature (`source` the file name), and the bodies outside components one
  more in the component imported into (named by `name`).
- **Texture coordinates:** a body whose material has a base colour image
  keeps the file's texture coordinates of that image (the set its
  `texCoord` names, `TEXCOORD_0` by default, moved by its
  `KHR_texture_transform`, v turned to run up the image), one per vertex,
  so its corners at the same point stay apart where their coordinates
  differ (a seam of the image). A mesh body keeps them as its
  triangulation's UV nodes, which the design file's B-rep data and the
  result store carry, and which a Move, a Scale (also a non-uniform one),
  a Mirror and the patterns keep on the copies.
- **Units and axes:** metres become millimetres (`unit_mm` is not read)
  and glTF's Y up becomes Z up ((x, y, z) to (x, -z, y)): each root
  node's placement is turned.
- **Appearances:** each material a body uses becomes one document
  appearance named after it (made unique; `glTF material <n>` without a
  name): the base colour (glTF's linear colour as sRGB), metalness,
  roughness, the opacity of a blended one (`alphaMode` BLEND: its alpha),
  emission (its strongest component as the strength, the colour scaled
  to it), transmission and the index of refraction (their extensions).
  Its base colour image (PNG or JPEG) is embedded as the texture, with
  its normal image, its occlusion image (`channel` `red`) and its image of
  metalness and roughness (one embedded image as the `roughness` map,
  `channel` `green`, and the `metalness` map, `channel` `blue`) as maps
  ([Texture map sets](app-and-agents.md#texture-map-sets)); the
  projection is `uv` where its bodies kept their texture coordinates, else
  `box`. The factors stay the appearance's values, used where there is
  no map; where the image of metalness and roughness is a map, the factor
  that is not 1 goes with it too (`factor`), as glTF multiplies the
  channels by them. The base colour factor of a material with a base
  colour image is the texture's `tint` too where it is not white (as
  sRGB), as glTF multiplies the image by it; the appearance's base colour
  stays the factor. A material with other images but no base colour image
  has no texture (a warning says so). The bodies also keep the base
  colour as their colour.
- **Wrap:** into a design with content, the file comes in inside a new
  component named after the file by default, as STEP
  ([Imports into a component of their own](#imports-into-a-component-of-their-own));
  `file_structure` answers `wrap` true for it.
- **Result:** as a STEP assembly's (`structure` `components`,
  `components`, `occurrences`; the bodies outside components first in
  `bodies`), or one base feature's when the file has no node with
  children. `warnings` say in words what is not taken: animations,
  skins, morph targets, points and lines, compressed meshes, sparse
  accessors, images other than PNG and JPEG, images of a material
  without a base colour image, extensions the reader does not read (`the
  file's extension KHR_lights_punctual is not read`), scenes other than
  the default one, a textured mesh without texture coordinates or with
  ones that cannot be read (`a textured mesh has no texture coordinates:
  its texture is projected as MitCad projects textures`), nodes that
  scale or mirror. One undo step (`Import robot.glb`); nothing stays of a
  failed import. A file without triangles is refused (`robot.glb has no
  triangles to import: points and lines are left out: MitCad imports
  triangles`); a damaged one with words (`robot.glb: the glTF binary file
  is damaged`), its detail (offsets, indexes) in the log (`import: glTF:
  …`).
- **Untrusted files:** every index, count, offset and stride is checked
  before use; files beside the file are read only from its folder or
  below (not an absolute path, a parent folder or a URL); more than 50
  million triangles are refused; the node tree is walked once per node,
  at most 64 deep.

The query `{"query": "gltf_file", "path": "robot.glb"}` answers the file
as the import reads it, without changing anything: `generator`, `nodes`
(each node the scene places, in the order of a walk from the roots:
`name`, `path` (names joined by `/`), `mesh`, `children` (count),
`triangles`, `texture_coordinates` (its mesh has some for its image) and
`uv_bounds` (their box as MitCad keeps them, `[[u, v] low, [u, v]
high]`, else null), `materials` (per primitive: `name`, `base_color`
sRGB, `alpha`, `metallic`, `roughness`, `texture`,
`metallic_roughness_texture`), `transform` (rows of 4 in the parent,
millimetres, a root's turned to Z up) and `world` (in the design)),
`meshes`, `triangles`, `materials`, `images` (read), `notes` (the words)
and `note_details` (each note with its detail for agents).

Tests: `core.gltf` (the reader on its test writer's files in every form,
cut short and damaged, and the public-domain sample), the model's
`gltf_tests` (`core/model-tests/files-formats`: components, occurrences,
appearances, texture coordinates and packed maps, one undo step,
wrapping, refusals, the sample) and the plan's unit tests
(`gltf_import.rs`: the triangles in millimetres with Z up, mirrored
nodes, seams of texture coordinates), `cli.import_gltf` (the sample
through OCCT: volumes, placements, appearances;
`tools/cli/tests/gltf_sample.json`), `gltf.corpus` (openly licensed sample files under
`MITCAD_GLTF_CORPUS`, each checked by its script of facts read from the
file; [development.md](../../../../docs/development.md#gltf-corpus)).

### .serp import

`{"cmd": "import_file", "path": "vase.serp"}` imports a `.serp` file, the
native file of an open-source NURBS modeller built on OCCT, format
versions 1 (a bare JSON scene) to 9 (a zip of the scene, its metadata, a
thumbnail and binary members). The model reads it itself
([core/serp](../../../serp/README.md),
`core/model/src/exchange/serp_import.rs`); the shapes are bodies without
history.

- **Bodies:** an object whose shape is a B-rep (OCCT's binary format, as
  the file keeps it) is a body read by the kernel's `import_brep`, a solid
  or a surface; an object's mesh is a mesh body (`triangle_body`). A body
  is named after its object and coloured by the object's colour, else its
  layer's. The design's bodies are one base feature (`source` the file
  name, named by `name`) in the component imported into.
- **Layers:** when the bodies lie on more than one layer, each body goes
  into a folder of the Bodies folder named after its layer's path
  (`Parts::Bolts`; [Folders of the Bodies folder](app-and-agents.md#folders-of-the-bodies-folder)).
  A hidden object, or one on a hidden layer (or below one), comes in
  hidden.
- **Blocks:** a block is a component named after it holding the block's
  shapes as bodies (named after the block, `<block> <n>` for several;
  the colour of its first placement), placed by an occurrence per placed
  block. The file keeps no placements, only each placed block's shapes
  where it is: the kernel finds the rigid motion from the block's shapes
  onto them (`Kernel::rigid_copies`, within 0.01 mm). A placed block that
  is not such a copy (scaled, mirrored, or changed after it was placed),
  and a hidden one, comes in as a body of the design where the file has
  it (a warning counts them). A block placed nowhere is left out (a
  warning names it).
- **Units:** the file's unit (`mm`, `cm`, `m`, `in`, `ft`) scales the
  shapes to millimetres (`unit_mm` is not read) and becomes the design's
  unit when the design has no features yet; a file without a unit, or
  with one MitCad does not know, is read in millimetres (a warning says
  so for an unknown one).
- **Left out:** curves and points (B-reps without faces), texts,
  hatches, dimensions, pictures, point clouds, scan paths, layouts and
  history records: a warning for each kind counts them (`not imported: 2
  curves and points`, `not imported: 1 point cloud`, `not imported: 3
  history records`; one whole message for one and for several). An
  object whose data cannot be read is left out with a warning in words
  (`the object "Bracket" on the layer Parts cannot be read: left out`);
  its index and why go to the log (`import: .serp: …`). A body the
  kernel's check finds not valid comes in as the file has it, with a
  warning.
- **Refused:** a file of a newer format version than the reader knows
  (`vase.serp: the file was made by a newer version of its program
  (format version 10; MitCad reads versions 1 to 9)`), never read half; a
  file that is not a `.serp` file or whose container is damaged, in words;
  a file without solids, surfaces or meshes (`vase.serp has no solids,
  surfaces or meshes to import: …`).
- **Wrap:** into a design with content, the file comes in inside a new
  component named after the file by default, as STEP
  ([Imports into a component of their own](#imports-into-a-component-of-their-own));
  `file_structure` answers `wrap` true for it.
- **Result:** as a STEP assembly's (`structure` `components`,
  `components`, `occurrences`; the design's bodies first in `bodies`)
  when the file has a placed block, else one base feature's; `warnings`
  as above. One undo step (`Import vase.serp`); nothing stays of a failed
  import.

Tests: `core.serp` (the reader on its test writer's files: both forms,
every version, a newer one, meshes, layers, colours, blocks, damaged and
cut-short files), the model's `serp_tests`
(`core/model-tests/files-formats`, the mock kernel: names, colours,
folders, hidden bodies, units, blocks as components, the summary of what
is left out, refusals, wrapping, one undo step), `cli.import_serp` (the
test file of `mitcad-cli serp-test-file` through OCCT: B-reps OCCT
wrote, a B-spline surface, a mesh, a block placed twice;
`tools/cli/tests/serp_sample.json`), `tools/ui-serp-test.sh` (File › Open and
File › Import), `serp.corpus` (real files under `MITCAD_SERP_CORPUS`,
each checked by its script;
[development.md](../../../../docs/development.md#serp-corpus)).

### 3MF import

`{"cmd": "import_file", "path": "plate.3mf"}` imports a 3MF file: a model
of the core specification, and a slicer's project whose meshes are in
other model parts of the package (the Production extension: a component
or build item of the root model whose `p:path` names
`3D/Objects/object_1.model`). The model reads it itself
(`mitcad_3mf::read_for_import`, `core/model/src/exchange/threemf_import.rs`)
and makes mesh bodies with the kernel's `triangle_body`; no history. The
print settings in the package are left alone (Import from Slicer reads
them, [Print profiles](printing.md#print-profiles)).

- **Bodies:** each part of the file (a mesh object, followed through the
  build's items and the components) is a mesh body named after the part:
  its `name`, else the name the package's settings file gives its object
  (`Metadata/model_settings.config`: the `name` metadata of the part with
  the mesh object's id in the object of the root model that places it,
  else the object's; `Metadata/Slic3r_PE_model.config`: the object's),
  else `Object <id>`. A part placed once comes in moved into place in the
  component imported into, all such parts one base feature (`source` the
  file name, named by `name`).
- **Components:** a part placed more than once (by several build items or
  components) is a component named after the part, holding its mesh once
  in the part's own coordinates (a base feature of its own), with an
  occurrence per placement. A placement that scales, shears or mirrors
  can be no occurrence: that copy comes in as a body moved into place (a
  warning says so).
- **Units:** the file's `unit` (micron, millimeter, centimeter, inch,
  foot, meter), read in millimetres; `unit_mm` is not read.
- **Appearances:** each base material colour (`basematerials`) becomes
  one document appearance named after the material (made unique; `3MF
  color #RRGGBB` without a name) with the colour as its base colour,
  set on the bodies; the bodies also keep the colour as their colour.
- **Open meshes:** a mesh of an object of type `model` that is not closed,
  or faces inwards, comes in as a mesh body with a warning (`Shell: its
  mesh is not closed (…): it came in as a mesh body, which Convert Mesh
  cannot make a solid`), as an STL file's; Convert Mesh refuses it later.
  Triangles that use a vertex twice are left out (a warning says how
  many).
- **Refusals:** a file that cannot be read is refused in words, nothing
  changed: not a zip archive (`plate.3mf cannot be imported as a 3MF file:
  not a zip package, as a 3MF file is: …`), no model part, a model part
  that is not a 3MF core `<model>`, an extension it requires other than
  the Production extension (`the file requires the 3MF Slice extension,
  which MitCad does not read`; Materials and Properties, Beam Lattice,
  Secure Content, … by name), a reference to an object that is not
  there, a vertex index out of range, or a build without items.
- **Wrap:** not by default: a 3MF file goes into the active component as
  STL and OBJ do; `wrap` true puts it in a new component named after the
  file.
- **Result:** as a STEP assembly's (`structure` `components`,
  `components`, `occurrences`; the bodies outside components first in
  `bodies`) when a part is placed more than once, else one base
  feature's; `warnings` as above. One undo step (`Import plate.3mf`);
  nothing stays of a failed import.

Tests: `core.3mf` (the reader: a package whose root model places objects
of `3D/Objects/object_1.model` through `p:path`, its names from the
settings file, the colour of the other part's base material; other
required extensions, missing parts and objects, a `p:path` outside the
root model refused; an open mesh kept by `read_for_import` with its
warning), the model's `threemf_import_2156_tests`
(`core/model-tests/files-exchange`, the mock kernel: a file of
`mitcad_3mf::write` with two coloured parts and a repeated placement as
mesh bodies, appearances and a component of two occurrences at their
positions, one undo step; an open mesh with its warning; refusals),
`3mf.corpus` (each slicer project under `MITCAD_3MF_CORPUS` imports its
meshes, named as its settings file names them),
(MitCad's 3MF export opened and imported with File › Import).

### .sldprt and .sldasm import

`{"cmd": "import_sldprt", "path": "part.sldprt", …}` (C++
`Document::command`, or `Document::import_sldprt(path, json)` for the
report alone) imports a `.sldprt` part's bodies, with its feature
history where it replays to them ([.sldprt feature
history](#sldprt-feature-history)), or a `.sldasm` assembly's components,
with its mates as joints ([.sldasm mates as
joints](#sldasm-mates-as-joints)) (`core/ffi-imports/src/sldprt_import.rs`; the
readers are [core/sldprt](../../../sldprt/README.md) and
[core/xt](../../../xt/README.md)).

- **A part:** the bodies its configuration keeps (the active one when the
  file was saved, or `configuration`, a name or number), read from their
  XT data and built by the B-rep builder of the imports, one base feature
  named after the file (source `<file>, <configuration>`), bodies named
  after the file (`<name> n` when there are several). A body's colour is
  its colour attribute, else the colour most of its faces have; faces of
  other colours get face appearances (when every stored face was built).
  One undo step.
- **An assembly:** its instance tree's references: each part file in each
  configuration a component of its own (its bodies a base feature), each
  sub-assembly a component whose occurrences are placed in it (from the
  tree, else from its own file), each reference an occurrence with the
  file's placement (metres become mm; one that is not rigid is placed at
  the origin with a warning). Suppressed references are left out, hidden
  ones hidden; a component kept inside the assembly (a virtual one) is
  left out with a warning. One undo step.
- **Nested sub-assemblies:** placed by recursion (`sldprt_import.rs`:
  `place_all` → `fill` → `follow`) down to 32 levels below the top, as
  the `.iam` import (`MAX_DEPTH`); deeper ones are left out with the
  warning `sub-assemblies nest too deep: the deepest are left out`. The
  import runs on the assembly imports' own 64 MiB stack ([Sub-assemblies
  nested deeply](#sub-assemblies-nested-deeply)).
- **Referenced files:** a file chosen for it (`files`: the saved path, or
  its file name alone, to the file), else where the assembly saved it,
  relative to the assembly as both were saved (also in a folder beside
  its own), beside the assembly, by the saved path's last folders under
  the assembly's folder, by name in the top assembly's folder tree, then
  in the `search_paths` folders (with their subfolders; hidden folders
  and links to folders are not walked). Of several files with the name
  the one whose path ends most like the saved one is taken, and a warning
  says that there are several. A file not
  found is an empty component marked with its saved path (as the
  [.iam import](#iam-import)'s). `list_files` lists the referenced files
  and how each is found (`files`: `saved`, `name`, `kind`, `found`,
  `found_by`, `path`, `occurrences`; `missing`), importing nothing.
- **Checks** (`checks`, `pass`): a part: bodies stored, every body built,
  every solid valid, each body's box holding its own geometry (its
  vertices and points along its edges, within 1 % of the box's diagonal,
  at least 0.05 mm). An assembly: no file missing or failed, each part's
  bodies within the box the assembly stores for that part and
  configuration (`boxes`: `compared`, `agree`).
- **Report** (`report`): a part: `container` (compound file or record
  container), `version`, `configurations` (`name`, `id`, `active`),
  `configuration`, `source` (`partition`, `imported features`, `none`),
  `transmits` (each XT transmit read: `stream`, `modeller_version`,
  `schema`, `nodes`, `bodies`), `bodies` (`name`, `kind`, `built`,
  `solid`, `valid`, `volume`, `faces`, `stored_faces`, `skipped_faces`,
  `unknown_edges`, `issues`, `bounds`, `geometry_bounds`,
  `box_holds_geometry`, `error`), `bounds`, `history`. An assembly:
  `container`, `version`, `occurrences` (`placed`, `hidden`, `suppressed`,
  `virtual`, `not_placed`, `not_rigid`), `files` (as `list_files`, with
  `outcome`: `bodies`, `assembly`, `missing`, `failed`; `error`; each
  configuration's part report with `built_bounds`, `stored_bounds`,
  `within_stored_bounds`), `parts` (`files`, `imported`, `missing`,
  `failed`), `assemblies`, `boxes`, `mates`. Both: `warnings`, `notices`,
  `seconds`. The command's result: `file`, `format`, `notices`, `report`.
- **Options:** `text`, `report_path`, `configuration`, `search_paths`
  (`search`), `files`, `list_files`, `no_history` (a part's stored bodies
  only, its history not replayed).

`mitcad-cli import-sldprt <file> [--save] [--report] [--configuration]
[--search] [--json] [--check] [--list-files]`; `--write-test <folder>`
writes the reader's test files (`sldprt_write_test_files`).

Tests: `core.xt` (the base schema, schema differences, damaged data, the
test bodies converted: a cube with a coloured face, a cylinder's ring
edges, the cone's and the spun surface's parameters), `core.sldprt` (both
containers, configurations, imported features' bodies, the instance tree;
the corpus test reads `MITCAD_SLDPRT_CORPUS` and skips without it),
`cli.import_sldprt_*` (the test files through OCCT: an assembly with a
sub-assembly, a hidden, a suppressed and a missing part, the file list,
an assembly's mates),
`cli.import_sldprt_sibling_folder` and `cli.import_sldprt_same_name` (moved
projects with two parts of one name; the search itself in
`core.import-base`, `file_search`),
`sldprt.corpus.1` to `.48` and `sldprt.corpus_slow.1` and `.2` (the parts
under `MITCAD_SLDPRT_CORPUS`, dealt by their known import times, those of
30 s or more to the slow ones, each imported with `--check` under a time limit per part,
counted by its first failing check or as over its time limit; one fails
when an import ends without a report otherwise, a part listed in
`tools/cli/sldprt-corpus-expected.txt` does not come in as it says or
fewer pass than `MITCAD_SLDPRT_MIN_PASS`).

#### .sldprt feature history

`import_sldprt` on a part also reads the feature tree of the
configuration it imports (`Contents/Config-<id>-ResolvedFeatures`; in a
part saved in 2006 or before, which keeps no such stream, the tree inside
its model stream `Contents/Config-<id>`; `mitcad_sldprt::history`) into
the import's design dump and replays it
as the `.f3d` import replays a design (`core/ffi-imports/src/sldprt_history.rs`).
The reader's full rules, feature kind by feature kind, are in
[core/sldprt: The feature history](../../../sldprt/README.md#the-feature-history).

- **Translated:** (also lofts, sweeps along 3D sketches, deleted, moved and
  copied bodies, Move Face, split lines and surface offsets of curved faces,
  variable fillets, named parameters and equations: [the
  list](../../../sldprt/README.md#what-the-history-reads-since-mitcad6526);
  and surface extrusions, surface cuts, scales, trimmed and extended surfaces
  and boundaries between two sections: [their
  records](../../../sldprt/README.md#what-the-history-reads-since-mitcad6547))
  sketches whose plane is read (points, lines, arcs, circles and ellipses,
  with the driving dimensions their geometry measures, and the
  horizontal, vertical and coincident relations they keep,
  `history::dims`: distances, circles' sizes and angles between two
  lines; in newer parts, from their feature stream, also diameters across
  a revolution's axis); extrusions
  (adding or cutting; blind to their first depth, mid-plane, through all,
  up to a face, up to a vertex or up to the next face; adding along the
  sketch's normal, cutting against it, the file's reverse flag turning
  either round; both sides, their tapers, a start off the sketch and a
  direction of their own); revolutions (their angle; their axis the
  sketch line the file names, a centre line or a profile edge, else
  looked for among the sketch's lines and the origin axes), each on the
  profile of the sketch right before it. Hole wizard holes (simple,
  tapped as their drilled hole, counterbore, countersink; their sizes and
  drill angle from the hole's named values, blind to their depth, a through
  hole that ends in a bore `to_next`):
  their centres are the points of their placement sketch that lie on the
  axis of a cylindrical face of the stored bodies with the hole's radius,
  drilled into the face the sketch lies on; a hole whose centres lie on
  no planar face of the stored bodies (drilled into a cylinder) starts on
  its sketch's plane, a construction plane before it. Fillets and
  chamfers: the file refers to their edges by ids into the body history,
  which is not read, so the edges are where the stored bodies show them
  (a fillet's cylindrical face tangent to two planes, a chamfer's planar
  strip between two planes: the edge where those planes meet, between
  the planes of the faces at its ends); where the stored faces do not
  name their features, a fillet or chamfer whose size another one of its
  kind shares is not translated (their edges are not told apart).
  Sketches lie on their plane or face as the file keeps it; centre lines
  are construction geometry, except a revolution's axis, along which the
  file closes a profile left open towards it. Further kinds (patterns,
  mirrors, shells, drafts, sweeps, sheet metal, …) are translated as the
  reader's README describes.
- **When it is replayed:** only when every feature that changes the
  bodies is translated. Folders, the origin, reference planes, axes,
  points and coordinate systems, annotations, cosmetic threads, sketch
  pictures and 3D sketches change no body. A feature that changes the
  bodies and is not translated is listed with its kind and what is
  missing (`translated` false, `notes`), and the part comes in as its
  stored bodies.
- **Kept only when it gives the stored bodies:** the file keeps the
  bodies of its last state only; they are the replay's one state, the
  last modelling feature's. The replay is kept when every stored body is
  matched (surfaces within the import's geometric tolerance, else volumes
  within 1e-6), no other body is made and no feature fell back; otherwise
  it is undone and the stored bodies come in, with the warning `the
  feature history is not used: …`. The same warning, with its reason, is
  given in every case the history is looked for and not kept: not read
  (`the part keeps no configuration`, `the part keeps no feature tree for
  its configuration`; a part that keeps no feature stream and whose model
  stream holds no tree read, `the feature tree of parts of this version is
  not read yet`), not replayable (`the history holds no feature that
  makes a body`, `features that change the bodies are not translated
  yet`) or replayed and not kept
  (`mitcad_sldprt::history::not_used_warning`).
- **Report** (`report.history`): `read`, `configuration`, `features`
  (`name`, `kind`: `sketch`, `extrude`, `revolve`, `hole` or the type of
  another feature, such as `fillet` or `chamfer`; `translated`,
  `notes`), `counts` (per kind: `read`, `translated`), `replayable`,
  `replayed`, `reason`, and when it was replayed `replay` (`outcomes` of
  its items, `bodies` compared, `extra_bodies`, `warnings`, `text`). The
  text report has a line `feature history: <kind> <translated>/<read>, …;
  replayed …` and the features not translated with what is missing. The
  application's Import Report says the same in its summary: the history
  kept, or the bodies only and why, the features read by kind and at
  most ten of those not translated with their notes.
- **Classes of the tree's nodes:** a node that refers to a class
  declared earlier takes it by its default name (English, Spanish,
  French or Russian), else by an earlier node of a known class named
  alike but for its numbers (`Эскиз1`, `Эскиз6`), else when only one
  class can be meant.
- **Option:** `no_history`: the stored bodies only.

Tests: `core.sldprt` (`history::tests`: nodes and their classes,
references tied to declarations, dimension values, sketch points, lines,
arcs, circles and planes in both layouts of the file, the design's
timeline, a feature not translated stopping the replay, references by
Russian default names and by names alike, and the history's report and
warning when it is not read, not translated or not kept). The corpus test
`history_corpus` reads every part's history under `MITCAD_SLDPRT_CORPUS`
and prints the counts per feature kind, skipped without it; it takes over
twenty minutes, so `core.sldprt` leaves it out (an ignored test) and the
ctests `sldprt.corpus_reads.1` to `.12` run it in twelve shards, with the
reader's and the mates' corpus tests, in the full check only.

#### .sldasm mates as joints

`import_sldprt` on an assembly turns the assembly's mates into joints
after it has placed the components (`core/import-sldprt/src/mates.rs`,
on any kernel of the model, its unit tests in `core.import-sldprt`; the
reader is `mitcad_sldprt::mates`,
[core/sldprt](../../../sldprt/README.md#mates)). The assembly's own mates
become joints of the root, each sub-assembly's (from its own file) joints
of its component; a sub-assembly filled by Locate Missing File gets its
mates too.

- **The sides:** each side of a mate keeps its component's placement
  (and, in newer files, its name or path of names); the occurrence placed
  there (and so named: the chain of instance names from the top, whatever
  the top assembly is called) is the side, a component at the identity
  ahead of the assembly's own planes; a side with neither a placement nor
  a name is the assembly's own geometry. Components placed alike are told
  apart by the faces the side's records name, else by a face of theirs
  on the side's plane or axis. A side on a component the file suppresses
  is listed as such. A mate is taken when its two sides give one pair of
  different occurrences (a width mate: two sides on each).
- **What a mate ties**, from its sides' geometry where the file places
  them (planes, axes of cylinders and cones, straight edges and circles,
  the last two also kept as XT pieces, points; a mate with one side read,
  that side named its component's default plane, `Front Plane@<component>`
  or `Front@<component>`, has the assembly's own origin plane along the
  same axis as its other side): a point on a plane, an axis or a point,
  coincident or distance planes (or a circle's plane), concentric or
  coincident axes, lines and circles, coincident circles, a plane and an
  axis or line in it or at a distance, parallel, perpendicular and angle
  mates, width mates (the middle planes of two pairs of faces). A mate
  that does not hold there (within 0.01 mm), and the kinds without a
  counterpart (tangent, slot, distance between axes, others), are not
  mapped.
- **One joint per pair of occurrences**, of the kind the motions all
  their mates leave free make: `rigid`, `revolute`, `slider`,
  `cylindrical`, `pin_slot`, `planar` or `ball`; two slides without a
  turn are a `planar` joint whose `rz` is held (limits 0 and 0); other
  sets of free motions are not mapped. Named after its mates
  (`Concentric1 + Coincident1`).
- **Frames on faces:** a side's face record names a face of the part's
  stored body (its id attribute); the MitCad face is the one at a point
  inside that stored face. On a planar face the joint's frame is a
  relative override (`frame_override.relative`, `nearest`), on the face
  itself when the face lies across the joint's axis (so a distance mate's
  gap is the joint's `offset`); a cylindrical or conical face on the
  joint's axis gives its own frame. The two frames are related by the
  joint's `angle`, `offset` and `flip`, so the joint holds at the stored
  placements and follows later edits of the faces. A side whose face is
  not found has a fixed plane (`"type": "plane"`) in its component. A
  joint that fails or would move a component is taken back.
- **Report** (`report.mates`): `read`, `in_joints`, `joints`,
  `not_mapped`, `sides_on_faces` and `sides` (of the joints made), `made`
  (`name`, `kind`, `mates`, `feature`, `on_faces`, `offset` mm when not
  zero, `turn_held`), `items` (per mate: `name`, `kind`, `outcome`
  `joint` or `not mapped`, `joint`, `note`: why not, in words),
  `sub_assemblies` (the same per sub-assembly with mates, with
  `assembly`). The text report's line `mates: N read, M in K joints
  (kinds), L not mapped; frames on faces: F of S sides` and a line per
  mate not mapped.
- **Not read:** which mates the file suppresses and their alignment flag
  (the import takes a mate where it holds at the stored placements, and
  the geometry gives the alignment), and which components it keeps fixed
  (no component is grounded).

Tests: `core.sldprt` (`mates_read_with_their_kinds_placements_and_geometry`:
kinds, placements, planes, axes, a line, a face record, a width mate; the
corpus test `mates_corpus` reads every assembly under
`MITCAD_SLDPRT_CORPUS` and checks that coincident mates' planes agree,
skipped without it), `core.import-sldprt` (the unit tests of `mates.rs`:
the joint kinds the mates' free motions make, width, circle and line
mates, sides related by a turn and a slide, sides found by their chain of
names, mates that do not hold), `cli.import_sldprt_mates` (the test
files' `Mated.SLDASM`: a planar joint on the cube's face, a revolute
joint, a planar joint between two cubes' faces 5 mm apart, a mate that
does not hold and a tangent mate listed).

## Mesh tools for reverse engineering

Tools that turn a scanned or exported mesh (a mesh body: an STL, OBJ or
3MF file's triangles, [Mesh bodies in surface
operations](#mesh-bodies-in-surface-operations)) into geometry to build
on, and edits that change a mesh's shape. The algorithms are in
`core/model-leaves/src/mesh_tools/`, pure Rust on the mesh's triangles
(`smooth.rs`, `offset.rs`, `align.rs`, `plane_cut.rs`, `check.rs`,
`bvh.rs` among them); the features in
`core/model/src/features/mesh_tools.rs` (Decimate, Repair, Remove Region,
Segment, Fit Surface) and `core/model/src/features/mesh_shape_tools.rs`
(Smooth, Combine, Offset and Shell, Align, Plane Cut); the
[mesh_section command](#mesh-sections-into-sketches) and the [mesh
queries](#mesh-queries-mesh_stats-mesh_triangles) in
`core/model-api/src/mesh_tools.rs`.

Every tool first joins the corners its triangles share (an STL file
stores each triangle's own three corners): vertices within a billionth of
the mesh's size (at least 1e-9 mm) of each other are one, and triangles
left without three corners are left out (`mesh_tools::joined`); Repair
counts its own welding instead.

The mesh edits are features in the timeline, as [Convert
Mesh](#convert-mesh-mesh_convert)'s Faceted solid is: each makes **new
bodies** of the mesh bodies it starts from and leaves them as they were,
and `add_feature` (also at a timeline position) hides them in the same
undo step (Combine hides its target and its tools, Align the mesh it
moves, not the target) and refuses a feature that fails with its reason,
so that nothing changes (`document/mesh_convert.rs`; a Show When
condition on the mesh body stays and is not followed while the edit is
in the timeline, as for Convert Mesh). A body that is no mesh body is
refused in words ("Decimate works on mesh bodies (triangles from an STL,
OBJ or 3MF file); the body picked is not one", `Smooth works on mesh
bodies …`; the body's uid only in the error's detail for agents). What a
feature did is its information (the `infos` of the feature query), in
words; where it gives a line for each kind of change, each line is a
whole message, for one and for several. A new mesh body's one face is
`<feature>:import(<n>)`.

**A mesh a tool cannot work on** is refused in words, with the places in
the error's `places` (painted while the pointer is over the message):

- *open*: Combine's booleans need closed meshes (`Combine needs closed
  meshes, and the target mesh is open (holes: 2, open edges: 24, edges of
  more than two triangles: 0). Repair Mesh fills holes and makes a mesh
  manifold`; the counts after a colon, as in Smooth's, Plane Cut's and
  Combine's other messages about openings; with several tools a tool is
  named by its number, `tool mesh 2`); a box (`{"kind": "box", "min",
  "max"}`) about each hole, a point at each edge of more than two
  triangles;
- *crossing itself*: Combine's inputs and the results of Offset and Shell
  may not cross themselves (`… and the tool mesh does: 12 pairs of its
  triangles cut through each other`); a point where triangles cross (at
  most 24, a tenth of the mesh's size apart). Two triangles cross when an
  edge of one, its ends on either side of the other's plane by more than a
  billionth of the mesh's size, passes through the other (on its edges
  too: meshes that cross along their triangles' edges cross; for
  neighbours at a corner strictly inside); touching, lying on each other
  and neighbours along an edge do not count.

Tests shared by the tools: `core/model/src/features/mesh_tools_tests.rs`
(`core.model`: each of Decimate, Repair, Remove Region, Segment and Fit
Surface on the mock kernel, the mesh body hidden in its undo step, the
refusals, a series of sections) and
`core/model/src/features/mesh_shape_tools_tests.rs` (`core.model`: each
of Smooth, Combine, Offset and Shell, Align and Plane Cut on the mock
kernel, the bodies hidden in its undo step, the information and the
refusals, an open and a crossing mesh refused with their places);
`core/model-leaves/src/mesh_tools/shape_tests.rs` (`core.model`: holes and
crossings counted with their places); `cli.mesh_tools`
(`tools/cli/tests/mesh_tools.json`: STL meshes through the OCCT kernel)
and `cli.mesh_shape_tools` (`tools/cli/tests/mesh_shape_tools.json`, its
cases under each tool below); the UI tests of every panel,
`tools/ui-mesh-tools-test.sh` (the shared
`tools/ui-scripts/mesh-tools.mitcad-ui`) and `tools/ui-mesh-shape-tools-test.sh`
(the shared `tools/ui-scripts/mesh-shape-tools.mitcad-ui`, also
`app.ui-windows-mesh-shape-tools` and `app.ui-macos-mesh-shape-tools`).
The algorithms' tests of the first five tools, the section and the
queries are in `core/model-leaves/src/mesh_tools/tests.rs` (`core.model`: a
noisy cylinder and a noisy box written by the test, as a scanner gives
them), of the other five in `core/model-leaves/src/mesh_tools/shape_tests.rs`
(`core.model`, on synthetic meshes); what each checks is under its tool.

### Decimate: mesh_decimate

```json
{"type": "mesh_decimate", "body": "F2.b0", "triangles": 5000, "tolerance": 0.05, "sharp_angle": "30 deg"}
```

```json
{"type": "mesh_decimate", "body": "F2.b0", "keep": 25}
```

Fewer triangles, to `triangles` (a whole number, at least 4) or within
`tolerance` (mm, more than 0 and at most 100), whichever comes first; one
of them is needed. Instead of `triangles`, `keep` gives the share of the
mesh's triangles to keep, in percent (unitless, more than 0 and at most
100): the count is worked out of the mesh as the feature finds it (its
triangles with shared corners joined, as `mesh_stats` counts them),
rounded, at least 4, so the feature keeps the share as it was entered
(Decimate Mesh's Keep (%)). `keep` and `triangles` together are refused
("Decimate takes a triangle count or a share of the triangles to keep,
not both"). Edges are collapsed one at a time, the cheapest first: a
vertex moves onto a neighbour (every vertex left is one of the mesh's),
the triangles on the edge go. The cost is the squared distance of the new
place from the planes of the triangles the vertex has carried (the
quadric error), so a collapse within the tolerance leaves every merged
triangle's plane within it.

- **Outline and sharp edges kept:** edges of one triangle (the outline,
  the rims of holes), of more than two, and edges whose triangles meet at
  more than `sharp_angle` (radians; 30 degrees when left out, at most 180)
  are feature edges. A vertex on none moves freely, one on two only along
  them (an edge keeps its line with fewer points), one on one or on three
  or more (a corner) stays.
- No collapse joins two sheets (the two vertices share a neighbour that is
  not across the edge), turns a triangle over or leaves one without area.
- Information: `Decimated to 600 triangles (from 1200); the surface
  moved up to 0.012 mm`. Default name `Decimate<n>`.

Tests: `core/model-leaves/src/mesh_tools/tests.rs` (decimation to a count
keeping the rims and within a tolerance flattening a box).

### Repair: mesh_repair

```json
{"type": "mesh_repair", "body": "F2.b0", "tolerance": 0.01, "max_hole": 10}
```

A new mesh body repaired, in this order:

1. **Weld:** vertices within `tolerance` (mm, 0 to 1; 0 welds none) of a
   vertex kept before them are that vertex (the nearest). Where that
   would leave an edge on other than two triangles in a mesh whose every
   edge is on two as it is (walls thinner than `tolerance`), the mesh
   keeps its topology instead, as Convert Mesh's Faceted solid welds it:
   only edges no longer than `tolerance` collapse, so a closed mesh stays
   closed.
2. Triangles left with two corners the same go (without area), and of
   triangles on the same three vertices all but the first (lying on
   another).
3. **Manifold:** at an edge of more than two triangles the two largest
   stay; a vertex where separate fans of triangles touch becomes one
   vertex per fan.
4. **Orient:** the triangles are turned to agree with their neighbours
   across every edge, a closed shell outwards, an open surface the way
   most of its area already faced. A piece that cannot be oriented (a
   one-sided surface) is oriented from its largest triangle, and across
   each edge where it then turns over onto its other side the smaller of
   the two triangles is removed; the rest is oriented again, the holes
   left are filled in step 5, and every closed shell is then turned
   outwards. A piece still left one-sided is left as it was, with a
   warning.
5. **Holes** up to `max_hole` across (mm; the diagonal of the box of the
   hole's rim) are filled: ears clipped in the rim's plane, or a fan to
   its centre where no ear is free (at most 4096 edges round). A rim that
   passes a corner twice is filled as the loops it makes there. No new
   triangle lies on an edge the mesh has, also not between corners at the
   same points as that edge's (copies of a corner that step 3 separated,
   which a later weld joins again), so the mesh stays manifold after a
   second Repair and in Convert Mesh. Without `max_hole` no hole is
   filled.

   Welded again at `tolerance` (as Convert Mesh's Faceted solid welds it)
   the result keeps every edge on at most two triangles: the
   holes are found and filled with step 3's copies of a corner joined
   again, so a hole that passes a point where surfaces touch is filled as
   the loops it makes there, and the corners where separate fans still
   touch are separated again afterwards. A fan's centre within `tolerance`
   of a vertex (a hole about the weld tolerance across) would be welded
   into it, so none is made: the fan is one from a corner of the hole
   whose new edges are all free, and without one the hole is left open
   and said. A triangle standing alone (none of its edges on another
   triangle) is removed before the fill (`Removed 1 triangle standing
   alone (none of its edges on another triangle)`): its rim filled would
   be the same triangle the other way round, which that weld leaves as
   the one triangle with its three edges open.
6. **Flat pieces:** a closed piece that encloses no volume and is flat
   within `tolerance` (two layers of triangles: a thin wall the weld
   pressed together in a mesh that is open elsewhere, or a flat open piece
   filled in its own plane) is removed and counted (`Removed 2 flat pieces
   with nothing inside`). A mesh of nothing else is left as it is.

Information, a line for each kind of repair: `Welded 478 vertices to
others`, `Removed 1 triangle lying on another`, `Turned 1 triangle to face
the same way as its neighbors`, `Removed 3 triangles where the surface
turned over onto its other side`, `Filled 1 hole in the mesh`, `1 hole
larger than the size to fill was left open`, or `the mesh needed no
repair`; the pieces that cannot be oriented are the warning's (`2 pieces
of the mesh could not be oriented …`). Default name `Repair<n>`.

What it left open is said too: with holes larger than
`max_hole`, the widest of them, rounded up to a micrometre (`The widest
hole left open is 12.346 mm across: a Largest Hole of at least that fills
it`); holes of more than 4096 edges (`1 hole with more than 4096 edges was
left open`); holes too small to fill at the weld (`2 holes too small to
fill at the weld tolerance were left open`); edges of one triangle that
make no closed rim (`Edges of one triangle only that make no closed rim,
left open: 5`, where the surface's open edges do not join up into a loop);
and every edge of one triangle left, corners at one point counted as one
(`Edges of one triangle only left in the mesh: 698`): the count Convert
Mesh's Faceted solid finds at the same weld.

Tests: `core/model-leaves/src/mesh_tools/tests.rs` (repair welding, orienting,
filling and leaving a large hole open);
`core/model/src/features/mesh_convert/faceted_tests.rs`
(`repair_mesh_makes_no_fan_centre_that_its_own_weld_would_join_to_a_corner`:
a hole about the weld across left open and said, Faceted solid at the same
weld finding it open only;
`repair_mesh_removes_a_triangle_standing_alone_rather_than_fill_its_rim`:
a lone triangle beside a box removed, the box converting;
`repair_mesh_keeps_a_closed_mesh_closed_where_its_weld_would_tear_it`;
`repair_mesh_removes_flat_pieces_without_volume_and_convert_mesh_counts_them`);
`cli.mesh_repair_weld_reported` (a reported
design's repairs converted at their welds).

### Remove Region: mesh_remove

```json
{"type": "mesh_remove", "body": "F2.b0",
 "lassos": [{"normal": [0, 0, 1], "points": [[0, 0, 20], [30, 0, 20], [30, 30, 20]]}],
 "brush": [[5, 5, 12]], "radius": "2 mm", "triangles": [17, 18], "through": false, "fill": true}
```

The triangles picked are removed; at least one of these picks them:

- `lassos`: polygons of at least 3 points drawn on a plane square to the
  view (in the component's coordinates), `normal` towards the viewer: the
  triangles whose centre, seen along the normal, lies inside (even-odd
  rule), of those facing the viewer (their normals within 85 degrees of
  `normal`), or all of them with `through`.
- `brush` with `radius` (mm): the triangles whose centre lies within the
  radius of a point.
- `triangles`: numbers in the mesh after its corners are joined (the
  stored order, triangles without three corners left out), as the
  [mesh_triangles query](#mesh-queries-mesh_stats-mesh_triangles) gives
  them; the Remove Region panel's **Select With** **Triangles** picks them.

With `fill` the holes the removed triangles leave are filled (any size; a
hole the mesh had before stays). Refused: nothing picked (`the region
picks no triangle of the mesh`), everything picked (`… nothing would be
left`), a brush without radius, a lasso of fewer than 3 points.
Information, a line for each count: `Removed 48 triangles from the mesh`,
`Filled 1 hole in the mesh`. Default name `RemoveRegion<n>`.

Tests: `core/model-leaves/src/mesh_tools/tests.rs` (lasso and brush removal;
`a_click_names_its_triangle_and_picked_triangles_go_by_number`: clicks
inside triangles of a noisy box, two removed by number, filled).

### Segment: mesh_segment

```json
{"type": "mesh_segment", "body": "F2.b0", "angle": "20 deg", "tolerance": 0.05}
```

The mesh split into regions by curvature, **one new mesh body per region**
(`<feature>.b0`, `.b1`, …, largest first; faces `<feature>:import(<k>)`):

1. Smooth patches: triangles joined across edges where their normals
   differ by at most `angle` (radians, more than 0 and at most 90
   degrees); edges of one or of more than two triangles end a patch.
2. A patch within `tolerance` (mm) of the plane fitted to it is a plane,
   else within it of the cylinder fitted to it a cylinder.
3. A patch that is neither is searched for planes inside it (grown from
   its largest triangles while each new triangle's corners lie within the
   tolerance of the region's plane, kept with at least a twentieth of the
   patch's area); what is left, piece by connected piece, is fitted again,
   and free-form where nothing fits.

At most 500000 triangles and 1000 regions. Information: `Found 3 regions of
the mesh; planes: 1, cylinders: 1, free-form: 0`. Default name `Segment<n>`.

Tests: `core/model-leaves/src/mesh_tools/tests.rs` (six planes of a box, a
cylinder and two planes of a cylinder).

### Fit Surface: mesh_fit_surface

```json
{"type": "mesh_fit_surface", "body": "F7.b0", "surface": "cylinder", "tolerance": 0.05}
```

A surface fitted to a mesh body (a region, typically one Segment made) as
a **new surface body** built by `Kernel::boundary_body` and named
`<feature>:import(<n>)`. `surface`: `auto` (the default, written only
otherwise), `plane`, `cylinder`, `cone`, `sphere` or `bspline`.

- Plane: through the points' mean, square to the direction they spread
  least along; the rectangle of their extent.
- Cylinder: the axis first where the triangles' normals are square to it,
  then the axis, its place and the radius refined by least squares on the
  vertices' distances (Levenberg-Marquardt); a cone likewise with its half
  angle (its tip may not lie inside the region); a sphere by the algebraic
  fit, refined. Each is bounded by the vertices' extent along its axis and
  around it; a gap round the axis of less than 45 degrees closes it all the
  way round. Faces of revolution are split into pieces of at most half a
  turn that share their edges; a sphere's face reaches at most 89.4
  degrees above and below its equator, which runs through the middle of
  the region.
- B-spline: a bicubic surface (4 to 12 control points each way) over the
  vertices' mean plane, fitted by least squares to their heights over it
  with a little smoothing, untrimmed; the region must face one side of
  that plane (`the region folds over …`).
- The deviation is the largest distance of a vertex from the surface.
  `auto` takes the first of plane, cylinder, sphere, cone and B-spline
  within `tolerance` and is refused when none is (`no surface lies within
  the tolerance 0.05 mm of the region; the closest, cylinder, lies up to
  0.3 mm from it`); a chosen kind is built anyway and warns when it lies
  farther than the tolerance.
- Information: `Fitted a cylinder of radius 10.002 mm; the mesh lies
  within 0.012 mm of it`. Default name `FitSurface<n>`.

Tests: `core/model-leaves/src/mesh_tools/tests.rs` (cylinder, plane, sphere,
cone and B-spline fits and their boundaries).

### Smooth: mesh_smooth

```json
{"type": "mesh_smooth", "body": "F2.b0", "amount": 0.5, "passes": 5, "sharp_angle": "30 deg",
 "keep_volume": true, "region": {"brush": [[5, 5, 12]], "radius": "2 mm"}}
```

Taubin's two-step smoothing, `passes` times (a whole number, 1 to 1000):
each vertex that may move goes `amount` (more than 0, at most 1) of the
way to the middle of its neighbours, then back away from it by a little
more (`mu = 1 / (0.1 - 1 / amount)`), which takes out a scan's noise
without shrinking the shape.

- `sharp_angle` (radians, at most 180 degrees; left out: none): an edge
  whose triangles meet at more than it is sharp; a vertex on two sharp
  edges moves only along them (the middle of its two neighbours on them),
  one on one or on three or more stays (a box stays a box).
- A vertex on the rim of an open mesh or on an edge of more than two
  triangles stays; with `region` (`lassos`, `brush` with `radius`,
  `triangles`, `through`, as [Remove Region](#remove-region-mesh_remove)
  picks them) only the vertices of picked triangles that lie on no other
  triangle move.
- `keep_volume` (default true, written only when false): on a closed mesh
  the free vertices then move along their normals, all by one distance,
  until the mesh encloses the volume it had (to a billionth; within a
  millionth is stated as kept). An open mesh has no volume: a warning
  with its holes painted.
- Refused: nothing free to move (`no vertex of the mesh is free to move:
  each lies on a rim, a sharp corner or outside the region`), a region
  that picks nothing.
- Information, a line for each: `Smoothed 1200 vertices (passes: 5);
  moved up to 0.08 mm`, `24 vertices were smoothed along sharp edges`,
  `The volume was kept at 4188.79 mm³` (or `The volume went from … to …
  mm³`). Default name `Smooth<n>`.

Tests: `core/model-leaves/src/mesh_tools/shape_tests.rs` (smoothing a noisy
sphere halves its noise and keeps its volume within a millionth, a noisy
box keeps its corners and faces, a region moves only its own vertices);
`cli.mesh_shape_tools` (a cylinder smoothed).

### Combine: mesh_combine

```json
{"type": "mesh_combine", "target": "F2.b0", "tools": ["F4.b0"], "operation": "join"}
```

`operation`: `join` (the volume of any of them), `cut` (the target's less
the tools'), `intersect` (the volume all share) or `merge` (the meshes put
into one body as they are, no boolean: where they overlap they still do).
`tools`: one or more mesh bodies, not the target, each once.

The booleans are the kernel's: each mesh (closed and not crossing itself,
see [Mesh tools for reverse
engineering](#mesh-tools-for-reverse-engineering)) becomes a faceted solid
as [Convert Mesh](#convert-mesh-mesh_convert)'s Faceted solid makes one
(welded within 0.00001 mm, coplanar neighbours within 0.5 degrees one
face), `Kernel::boolean` joins, cuts or intersects the tools one after the
other with what the target has become, and the result's faces are
triangulated again (`Kernel::triangle_mesh`, their planes exactly).
Refused: a solid that does not build, nothing left (`nothing is left: the
target mesh and the tool mesh share no volume`). Information: `Joined 2
meshes: a closed mesh enclosing 14000 mm³ (triangles: 44)` (`Cut …`,
`Intersected …`; a result that is not closed warns, its holes painted),
`Merged 2 meshes into one body (triangles: 24)`. Default name
`MeshCombine<n>`.

Tests: `cli.mesh_shape_tools` (boxes' STL meshes joined, cut and
intersected by the OCCT kernel to 14000, 6000 and 2000 mm³).

### Offset and Shell: mesh_offset

```json
{"type": "mesh_offset", "body": "F2.b0", "distance": 2}
{"type": "mesh_offset", "body": "F2.b0", "mode": "shell", "side": "inward", "distance": 2,
 "openings": {"lassos": [{"normal": [0, 0, 1], "points": [[-5, -5, 20], [25, -5, 20], [25, 25, 20]]}]}}
```

Each vertex moves so that the planes of its triangles move by the
distance: the least-squares solution of `n · v = 1` over its triangles'
normals, each weighted by the triangle's angle at the vertex, leaving out
the directions in which its normals spread less than 2 percent of the most
(along a flat or gently curved surface, along a sharp edge), and at most
4 times the distance long. On a flat face a vertex moves along the
normal; at a box's edge and corner each face moves by the distance and
the corner stays sharp; on a smooth surface about along its normal.

- `mode` `offset` (the default): the surface moved by `distance` (mm, more
  than 0, at most 100000) to `side`: `outward` (the default, along the
  triangles' normals, out of a closed mesh) or `inward`; `both`: the
  closed wall between the surface moved by the distance each way.
- `mode` `shell`: a closed wall `distance` thick on `side` of the surface
  (`outward`, `inward`, `both`: half each way); `openings` (only for a
  shell; picked as [Remove Region](#remove-region-mesh_remove) picks
  triangles) are taken out first, and every rim (the openings', an open
  mesh's edges) is joined across the wall by a strip of triangles. The
  result is closed.
- Trimmed: the vertices move one by one and none are merged, so an offset
  towards the inside of a sharp edge or corner farther than the triangles
  beside it are wide turns those triangles over (their normal against the
  original's, or an edge pointing back), as does one larger than the mesh
  is round. On a closed mesh (each edge on two triangles running along it
  opposite ways, facing out) the offset, or the side of the wall that
  turned, is then built again from the distance to the mesh
  (`mesh_tools/offset_field.rs`): the surface where the signed distance
  (to the surface kept, the openings taken out, for a shell's side, which
  then ends on the openings) is the distance, contoured on a grid of cubes
  a quarter of the distance wide (at most 400 across the mesh) by dual
  contouring, each cube's vertex where the planes through the surface's
  crossings of its edges meet best, so that planes stay planes and sharp
  edges and corners stay sharp where the offset moves towards them; one
  moving away from a sharp edge rounds it, as an offset does. Each rim of
  a shell's sides is joined to the other side's by a strip of triangles.
  The information adds a line `The moved surface was trimmed where it
  turned over`.
- Refused: on a closed mesh, a distance the shape cannot take: the
  trimmed offset would not keep the mesh's shape (its pieces, holes and
  rims) because it splits apart, closes or opens a hole or leaves nothing
  (`Offset by 6 mm is more than the mesh can take: where its sides come
  closer than that allows (places: 12), the offset surface would split
  apart, close a hole or vanish; a smaller distance works`, painted at
  each triangle from whose middle a part of the mesh facing back lies
  nearer than twice the distance along its normal); on an open mesh, a
  distance that turns triangles over (`Offset by 6 mm turns 12 triangles
  over where the mesh curves tighter than that; a smaller distance
  works`, the turned triangles painted); a result that crosses itself
  (see [Mesh tools for reverse
  engineering](#mesh-tools-for-reverse-engineering)); a mesh with an edge
  of more than two triangles for a wall.
- Information, each line a whole message: `Offset 2 mm outward` and a
  line `The surface lies 2 to 3.4641 mm from the mesh` (the least and the
  most distance from the mesh, measured at the offset's vertices and its
  triangles' middles: a box's faces 2 mm out, its sharp corners 2√3 mm),
  `Offset 1 mm both ways: a closed wall 2 mm thick`, `Shelled 2 mm inward:
  a closed wall (triangles: 28)` and a line `The wall is open at 1 rim`
  for its rims. Default name `MeshOffset<n>`.

Tests: `core/model-leaves/src/mesh_tools/shape_tests.rs` (an offset box's faces
lie exactly the distance out, the distance measured: 2 to 2√3 mm; an
offset sphere within 2 percent of it; a shell with an opening and a
hollow are closed walls of the expected volume; a torus offset inward
past its tube turns triangles over); `cli.mesh_shape_tools` (offset to a
24 mm cube, shelled with and without an opening).

### Align: mesh_align

```json
{"type": "mesh_align", "body": "F4.b0", "target": "F2.b0", "best_fit": true,
 "pairs": [{"from": [10, 10, 0], "to": [0, 0, 0]}, {"from": [30, 10, 0], "to": [20, 0, 0]},
           {"from": [10, 30, 0], "to": [0, 20, 0]}]}
```

The mesh `body` moved by a rigid move onto `target` (another body: a mesh
body, or a solid or surface body by its faces' triangles within 0.01 mm),
as a new mesh body:

1. `pairs` (none, or three or more not all on one line): `from` a point
   on the mesh, `to` where it belongs on the target, both in the
   coordinates of the feature's component (the bodies are its own; not
   the design's where an occurrence places the component); the rotation
   and shift that bring the `from` points nearest to the `to` points
   (least squares, Horn's unit quaternion method).
2. `best_fit` (default true, written only when false): iterative closest
   points, point to plane: an even sample of the mesh's vertices (at most
   8000), each paired with the target's nearest point (a tree of boxes
   over its triangles), pairs farther apart than three times the median
   left out, the small rotation and shift that most reduce the distances
   along the target's normals applied, or along the way to the nearest
   point where that lies on an edge or a corner of the target; until the
   move is below a billionth of the size (at most 200 iterations;
   stopping there warns).

Point pairs, best fit or both; refused: fewer than three pairs, pairs on
one line, the target the mesh itself, too few points near the target for
a best fit. The deviation left is measured over all the vertices: the
largest distance to the target and the root mean square. Information:
`Moved 14.1421 mm and turned 0°; the mesh lies within 0 mm of the target,
0 mm on average (root mean square)`. Default name `MeshAlign<n>`. A point
cloud's alignment shares the algorithm (`mesh_tools::align::align` takes
points; [Align a point cloud](#align-a-point-cloud)).

Tests: `core/model-leaves/src/mesh_tools/shape_tests.rs` (a box moved 25 degrees
and 40 mm is brought back within 0.0001 mm by three rough pairs and best
fit, and by best fit alone from 3 degrees; a box of 8 corners 0.06 mm off
along any axis); `cli.mesh_shape_tools`
(aligned back).

### Plane Cut: mesh_plane_cut

```json
{"type": "mesh_plane_cut", "body": "F2.b0", "plane": "F8", "keep": "both", "cap": true}
```

The mesh cut by `plane` (an origin plane, a construction plane, a planar
face) into the piece above it (on the side its normal points to,
`<feature>.b0`, face `<feature>:import(0)`) and the piece below
(`.b1`, `import(1)`); `keep`: `both` (the default), `above` or `below`
(that piece only, `.b0`).

- A vertex within a billionth of the mesh's size of the plane lies in it
  and belongs to both pieces; a triangle across the plane is clipped, the
  point where an edge crosses the plane shared by the triangles of that
  edge; a triangle in the plane belongs to neither.
- `cap` (default true, written only when false): each piece's rims in the
  plane are closed by triangles in the plane, the rims nested as the
  section is (an outline with holes, islands in holes): each hole joined
  to its outline by a bridge from its rightmost corner, then ears
  clipped. A closed mesh gives closed pieces whose volumes add up to its
  own. A cut that runs across an opening of an open mesh cannot be capped
  and is refused with the holes painted (`… or cut without a cap`).
- Refused: a plane that does not cut the mesh (`the plane does not cut the
  mesh: the whole mesh lies above it`), a piece wanted with no triangle.
- Information, a whole message for each side: `Cut the mesh, the cut
  capped: kept the pieces above (6000 mm³) and below (2000 mm³)`, `Cut
  the mesh, the cut left open: kept the piece below`. Default name
  `PlaneCut<n>`.

Tests: `core/model-leaves/src/mesh_tools/shape_tests.rs` (a sphere and a torus
cut by planes, through vertices and not, give closed pieces whose volumes
add up to the mesh's); `cli.mesh_shape_tools` (cut by a plane into 6000
and 2000 mm³).

### Mesh sections into sketches

| Command | Fields | Result |
|---|---|---|
| `mesh_section` | `body` (a mesh body); `sketch` (into this sketch) or `plane` (a new sketch on it), one of the two; `tolerance` (mm, more than 0, at most 10; 0.05); `count` (1 to 200; 1, with `extent` `mesh` 10); `spacing` (mm, not 0 with `count` above 1; not with `extent` `mesh`); `extent` (`plane`, the default: From Plane; `mesh`: Whole Mesh, with `plane` only) | `sketches` (uids, the first first), `names`, `curves`, `lines`, `arcs`, `circles`, `missed` |

`mesh_section` (`core/model/src/document/mesh_sections.rs`) cuts a mesh
body by a sketch's plane and puts the section into the sketch as its own
lines, arcs and circles; with `count` it makes a series of parallel
sections, a sketch each:

```json
{"cmd": "mesh_section", "body": "F2.b0", "plane": "F4", "tolerance": 0.05, "count": 3, "spacing": 2}
{"cmd": "mesh_section", "body": "F2.b0", "sketch": "F5"}
```

- `sketch`: the first section goes into it (its plane, in its frame); or
  `plane` (as `sketch.create` names one: `xy`, a construction plane
  `"F4"`, `{"face": …, "body": …}`): a new sketch on it in the active
  component.
- `tolerance`: how far a curve may lie from the section's points.
  `count` sections in all; `spacing` between neighbours along the first
  sketch's normal. The further sketches lie on XY of the first one's
  component in a frame of their own moved along the normal (they do not
  follow the first one's plane); a plane of the series that misses the
  mesh makes no sketch (`missed`).
- The cut: each triangle the plane crosses gives a segment between the two
  edges it crosses; segments that share an edge join into polylines,
  closed ones counter-clockwise. A vertex lying in the plane counts as
  just above it.
- The fit: a closed polyline of 8 or more points within the tolerance of
  one circle is that circle. Otherwise it is cut into runs from its
  sharpest corner on, each as long as a straight line between its ends or
  an arc through its ends (its centre on their bisector, fitted to the
  points between) stays within the tolerance of every point; an arc is
  taken where it runs half as far again as the line and bulges at least
  half the tolerance from its chord. A closed polyline's last and first
  curves are one where they are the same line or arc.
- The curves are the sketch's own (not linked to the mesh; they stay when
  it changes, as an inserted drawing's do), neighbouring curves sharing
  their end points. One undo step for all (`Mesh Section`, `Mesh
  Sections`); a failure takes back what was made. Refused: a body that is
  no mesh body (`Mesh Section cuts mesh bodies …`; a sketch's Intersect
  cuts solids and surfaces), a mesh body after the sketch or in another
  component, a first plane that does not cut the mesh.
- Whole Mesh, `"extent": "mesh"` (the Mesh Section panel's default
  Extent): the plane gives only the direction (its normal) and
  need not cut the mesh. The mesh's extent along the normal is the lowest
  and highest distance of its triangles' corners from the plane; it is
  split into `count` equal steps and a section goes through the middle of
  each (at lowest + (k + 0.5) × height / `count`), so the ends lie half a
  step inside the mesh (a plane through an extreme would only touch a
  corner or a flat face). Every section, the first too, is a new sketch
  on XY of the active component in a frame of its own: the plane's frame
  moved along its normal. No sketch is made on the plane itself. A plane
  of the series that gives no curves counts as `missed`. Refused: a
  `sketch` (`… takes a plane, not a sketch`), a `spacing` (it follows
  from `count` and the height), a mesh flat across the plane's normal, a
  curved face's plane.

```json
{"cmd": "mesh_section", "body": "F2.b0", "plane": "xy", "extent": "mesh", "count": 10}
```

Tests: `core/model-leaves/src/mesh_tools/tests.rs` (sections of the noisy
cylinder and box: a circle, four lines and a slot's two lines and two
arcs), `core/model/src/features/mesh_tools_tests.rs` (a series of
sections; Whole Mesh from a plane below the mesh),
`core/model-api/src/mesh_tools.rs` (the command, `extent`),
`tools/cli/tests/mesh_tools.json` (Whole Mesh through the OCCT kernel).

### Mesh queries: mesh_stats, mesh_triangles

| Query | Fields | Result |
|---|---|---|
| `mesh_stats` | `body`: a mesh body | its counts after its corners are joined: `vertices`, `triangles`, `open_edges` (edges of one triangle), `non_manifold_edges` (of more than two), `holes` (loops of open edges), `area` (mm²), `closed` (no open and no non-manifold edge); for a closed mesh also `volume` (mm³, the volume it encloses). Refused for a body that is no mesh body |
| `mesh_triangles` | `body`: a mesh body; `point` [x, y, z] (in the coordinates of the body's component, where a click hit the mesh) or `triangles` (numbers), one of the two, not both | `body`, `count` (the mesh's triangles), `triangles`: [{`triangle` (its number), `corners` (its three corners, [x, y, z] each, in the body's coordinates), `distance` (mm from `point`, with `point` only)}]; empty for a mesh without triangles. Refused for a body that is no mesh body |

```json
{"query": "mesh_stats", "body": "F2.b0"}
```

```json
{"query": "mesh_triangles", "body": "F2.b0", "point": [8, 2, 10]}
```

```json
{"query": "mesh_triangles", "body": "F2.b0", "triangles": [17, 18]}
```

`mesh_triangles` numbers a mesh body's triangles as `mesh_remove`'s
`triangles` takes them (the mesh after its corners are joined: the stored
order, triangles without three corners left out). With `point` it gives
the triangle nearest to the point, with its `distance`; with `triangles`
those numbers, a number past the mesh's triangles left out. The Remove
Region panel's **Select With** **Triangles** asks it for each click on
the mesh and sends the triangles picked as `mesh_remove`'s `triangles`
(app/COMMANDS.md, "Remove Region's Triangles"). Code:
`core/model-api/src/mesh_tools.rs`, the nearest triangle
`mitcad_model::mesh_tools::region::triangle_at`.

Tests: `core/model-api/src/mesh_tools.rs` (the query `mesh_stats`;
`mesh_triangles_by_a_point_and_by_numbers`, mock kernel: a point on a
face, a point off the mesh, numbers, the refusals) and
`core/model-leaves/src/mesh_tools/tests.rs`
(`a_click_names_its_triangle_and_picked_triangles_go_by_number`).

## Point clouds

A point cloud is the points of a scan kept in the design as a reference:
to model from, and to check a made object against its design with
[Point Cloud Deviation](#point-cloud-deviation). It is not a body: no
feature refers to it, and it is never exported. The point cloud tools
[align it](#align-a-point-cloud), [filter it into a new
cloud](#filter-a-point-cloud) and [rebuild it as a mesh
body](#reconstruct-a-mesh-from-a-point-cloud) (a base feature holding
the triangles, which does not refer to the cloud). Inserting, moving,
showing, hiding, renaming and deleting one is an undo step that
recomputes nothing. The points are embedded in the design file (no path
is kept), except a full import's, which are in a point data file beside
it ([Survey point clouds](#survey-point-clouds)). They are single
precision relative to the cloud's own origin (double precision, the
middle of the points' box when they came in), so a scan far from the
design's origin keeps micrometre detail. A cloud is placed in a
component (the occurrence it is in, from the root) and moved there by a
rigid motion: a point's place in the design is the occurrence's
transform after the cloud's placement, applied to the origin plus the
point.

Files (`core/model-leaves/src/point_cloud_files.rs`):

| File | Read |
|---|---|
| PLY (a file whose first line starts `ply`, whatever its name) | ASCII, binary little-endian and binary big-endian: the `vertex` element's `x`, `y`, `z` (any numeric type) and its colour (`red`/`green`/`blue`, `r`/`g`/`b` or `diffuse_*`; bytes, 16-bit values or 0 to 1 floats); other properties and elements (faces, edges) passed over, also before the vertices |
| XYZ, PTS, TXT | a point per line, `x y z`, then optionally `r g b` (six numbers) or an intensity and `r g b` (seven or more, as PTS writes it); spaces, tabs, commas or semicolons between; `#` and `//` comment lines, a PTS count line and a header line skipped |
| CSV (by a `.csv` name) | a header naming the columns (`x`, `y`, `z`, and `r`, `g`, `b` or `red`, `green`, `blue`, any case and order), else as XYZ |

A point that is not three finite numbers is left out and counted in a
warning. A file with more points than `max_points` is thinned evenly
while it is read (every n-th point, starting with the first) with a
warning. Refused in words, at once: a file with no points, a damaged PLY
header, a PLY element up to the vertices that counts more items than the
file has bytes or has items but no properties.

**Streamed files.** `insert_point_cloud` with a `path` streams the file
in bounded batches (`point_cloud_files::read_cloud_file`), whatever its
size: a PLY once (its header gives the count; the element and vertex
counts are held to the file's size), XYZ, PTS and CSV twice (counted,
then read). Only `data` given as base64 has a limit, 1 GiB: "the file is
… MB, more than the 1024 MB a point cloud is read from in memory: give
its path instead". The memory an import holds does not grow with the
file: Most Points (`max_points`) holds the points kept, All Points
(`all_points`) one chunk and the display sample (at most
`display_points`). The progress goes to the model job's monitor, its
feature `Megabytes read` counting the megabytes read of the file's
megabytes (a text file's twice), so the application's progress shows
"Megabytes read (120 of 10240)"; the monitor's Cancel (or the memory
guard) stops the read, and a cancelled or refused insert changes
nothing. A test's job delay (`RecomputeMonitor::set_test_delay`) waits
at each batch.

| Command | Fields | Result |
|---|---|---|
| `insert_point_cloud` | `path` (a file) or `data` (its bytes, base64, with `file_name`, which also tells CSV from XYZ), `name` (the next free `PointCloud<n>`), `occurrence` (the component's occurrence path from the root, `"O1/O4"`; the active component's first occurrence when left out, the root while the root is active), `unit` (`mm` default, `cm`, `m`, `in`, `ft`: point cloud files say nothing of their unit), `max_points` (2 000 000; 1 to 20 000 000), or `all_points` (true: every point, [a full import](#full-imports-of-every-point); not with `max_points`: "give the most points to keep or all points, not both") with `display_points` (2 000 000, 1 to 5 000 000; only with `all_points`: "the points shown are a full import's: give them with all_points") | `name`, `count` (points kept), `file_points` (points in the file), `stored` (true for a full import), `warnings`. Undo step `Insert PointCloud1`. A name taken is refused |
| `move_point_cloud` | `name`, `rotate` ({`origin` (the component's origin), `axis`, `angle` (degrees)}), `translate` ([x, y, z] mm): turned, then moved, in its component, after its placement | `{}`. Undo step `Move PointCloud1`; a motion that moves nothing is none |
| `place_point_cloud` | `name`, `occurrence` (another component's occurrence path; `""` the root), `reset` (true: back where it came in, no placement) | `{}` |
| `set_point_cloud_visible` | `name`, `visible` | `{}`. Undo step `Show …`/`Hide …` |
| `rename_point_cloud` | `name`, `new_name` | `{}`. The deviations of the cloud follow it |
| `delete_point_cloud` | `name` | `{}`. A deviation of it then says that it is gone |

| Query | Fields | Result |
|---|---|---|
| `point_clouds` | — | per cloud, in the order inserted: `name`, `visible`, `occurrence`, `placement` ({`linear` row by row, `translation`}), `origin`, `file_name`, `file_points`, `count` (a full import's: every point), `colored`, `bounds` ([min, max] in design coordinates at the marker); a full import also `"stored": true`, and `"missing": true` while its point data file is not found |
| `point_cloud_points` | `name`, `max_points` (at least 1: the points thinned further, every n-th) | `name`, `count` (the points given), `cloud_count` (the cloud's points), `step` (every `step`-th point given), `points` (base64 of little-endian 32-bit floats, x, y, z per point from the origin; a full import's display sample), `linear` and `translation` (the transform into the design, the origin included), `colors` (base64 of r, g, b bytes per point, or null) |
| `point_cloud_deviation` | as [Point Cloud Deviation](#point-cloud-deviation) below | the statistics |

In the design file: `point_clouds` (`file/mod.rs`). The `.serp` import
brings a file's point clouds in as such items, and so does the
`.solidcraft` import (`core/import-solidcraft/docs/solidcraft.md`). A
design turned by Reorient turns each cloud's placement with its
component. When the cloud's occurrence, or one above it, is moved to
another parent ([Moving an occurrence to another
parent](assemblies.md#moving-an-occurrence-to-another-parent)), the
cloud's `occurrence` follows it in the same undo step (`updated` names
the cloud), so it stays where it is in the design and a deviation kept of
it measures the same points. In the application: Insert › Point Cloud
(app/COMMANDS.md "Point Clouds").

**The point cloud tools** (`core/model-leaves/src/point_cloud_tools`,
`core/model-commands/src/document/point_cloud_tools.rs`, `api/point_clouds.rs`)
place a scan on the design, clean it and build a mesh of it. Each leaves
the cloud it works on as it is, except Align, which moves it. The places
they take (point pairs, a region, a crop box or lasso) are in the
design's coordinates at the marker, as the `point_clouds` query's
`bounds` are. Run inside a model job they report their progress and stop
when the job is cancelled. Refusals are in words. Align Point Cloud,
Point Cloud Deviation and Reconstruct Mesh work on a full import's
display sample within their own limits; Filter reads every point of one
as [its section](#filter-a-point-cloud) says. In the application: Align
Point Cloud, Filter Point Cloud and Reconstruct Mesh (app/COMMANDS.md
"Point Cloud Tools"). MCP: the three commands' schemas in
`core/mcp/src/schemas/annotations.rs`.

Code: `core/model-leaves/src/point_cloud_files.rs`,
`core/model/src/document/point_clouds.rs` (`PointCloud`),
`core/model-api/src/point_clouds.rs`. Tests: the readers' and the
cloud's own (`point_cloud_files.rs`, `document/point_clouds.rs`: PLY
ASCII and binary both ways, XYZ, PTS, CSV, thinning, a cloud 2 km out
keeping a micrometre, a file streamed from its path, thinned, its
progress and cancel), the imports'
(`core/model-tests/files-formats/src/serp_tests.rs`,
`core/import-solidcraft/src/point_clouds.rs`), the tools' api tests with
the mock kernel (`core/model-tests/analysis/src/point_cloud_tools_tests.rs`)
and the tools' UI tests `tools/ui-point-cloud-tools-test.sh`,
`app.ui-windows-point-cloud-tools` and `app.ui-macos-point-cloud-tools`.

### Point Cloud Deviation

Each sampled point's distance from a body's faces (`body`, a uid; only
the faces named in `faces`, when given), measured on the exact faces,
their edges and vertices, never a tessellation (`Kernel::boundary_distances`;
with `faces`, `Kernel::boundary_nearest`), the cloud's points taken into
the body's own coordinates where Print Analysis places the body (its first
shown occurrence). With a sign (`signed`), a point inside the material
(`Kernel::points_inside`) is negative and one outside positive; a sign
needs a body that encloses a volume (a closed solid): asked of an open
surface or a mesh it is refused in words ("the body encloses no volume
… measure the deviation without a sign"); left out, a closed solid is
signed and anything else is not. With `faces` a point's sign comes from
the whole body (inside or outside its material), its distance from those
faces only; a face name the body does not have makes the measuring fail
in words. A cloud larger than `max_samples` is sampled every n-th point.
Run inside a model job, the query reports its progress between the
kernel's calls (4096 points each) and stops when the job is cancelled.
It changes nothing in the design.

| Field | Value |
|---|---|
| `cloud` | the point cloud's name |
| `body` | a body uid |
| `faces` | face names; every face of the body when left out |
| `tolerance` | mm, greater than zero (0.1) |
| `max_samples` | 1 to 2 000 000 (100 000) |
| `signed` | true, false, or left out (signed for a closed solid) |
| `worst` | the query only: how many farthest points to list (10) |
| `distances` | the query only: each sampled point's distance too (false) |

The answer: `cloud`, `body`, `body_name`, `signed`, `tolerance`, `points`
(the cloud's), `step` (every `step`-th point was measured), `sampled`,
`measured`, `failures`, `mean_abs_mm`, `mean_signed_mm` (the plain mean
without a sign), `rms_mm`, `max_abs_mm`, `min_mm`, `max_mm`,
`within_tolerance` (|d| ≤ tolerance), `within_tolerance_fraction`,
`outside`, `inside`, `on_boundary` (|d| ≤ 1e-6 mm), `worst` (the farthest
first: `index` in the cloud, `point` and `closest`, the nearest point of
the faces, in design coordinates, and the signed `distance`), and with
`distances` one number per sampled point in the cloud's order (the `i`-th
is point `i * step`'s; `null` where it failed). A cloud or body that is
gone is refused in words.

A deviation is kept in the document as an [analysis](construction-measure.md#analyses) with
`"type": "point_cloud_deviation"` (default name `Deviation1`, …): the
fields above but `worst` and `distances`, and `limit` (mm, the colour
scale's; left out: the farthest distance measured). With `faces` the
analysis keeps them and measures from those faces only, as the query
does: `"faces": ["F2:end(r{c1})"]`.

```json
{"type": "point_cloud_deviation", "cloud": "PointCloud1", "body": "F2.b0",
 "tolerance": 0.1, "max_samples": 100000, "signed": true}
```

The `analyses` query gives it `error` while its cloud or body is not
there ("the point cloud Scan is gone"). In the application: Inspect ›
Point Cloud Deviation (app/COMMANDS.md "Point Cloud Deviation").

Code: `core/model/src/document/point_clouds.rs` (`PointCloudDeviation`,
`Document::point_cloud_deviation`), the kernel's `boundary_nearest`
(`core/ffi-kernel/src/kernel/point_clouds.rs`, `core/cpp/bridge/point_clouds.cpp`).
Tests: the api's with the mock kernel
(`core/model-tests/analysis/src/point_cloud_tests.rs`: signs and means
of points moved out and in from a block's faces, sampling, an open
surface refusing a sign, the analysis following a rename), the kernel's
(`core/tests/test_bridge.cpp`, `test_point_cloud_deviation_of_a_block`:
the means within 1e-6 mm), and the UI tests
`tools/ui-point-cloud-deviation-test.sh`.

### Align a point cloud

A cloud moved onto a target by a rigid motion: a body (`body`; its exact
faces through `Kernel::boundary_nearest`, only those named in `faces`
when given, where Print Analysis places the body; a mesh body by its
triangles as stored, the exact closest point of the nearest triangle
through a tree of the triangles' boxes) or another cloud
(`target_cloud`; its nearest point through a k-d tree). The motion
starts from:

- `"start": "placed"` (the default): where the cloud is;
- `"start": "shape"`: the cloud's middle and main axes (the eigenvectors
  of its covariance) turned onto the target's (a body's or mesh's
  surface sampled by area), each of the 24 turns that map axes onto axes
  tried with 20 rounds of the best fit on at most 1000 points, the
  closest kept (the root mean square divided by the share of points
  matched);
- `pairs` (`"start"` left out or `"pairs"`): at least three picked point
  pairs, `{"cloud": [x, y, z], "target": [x, y, z]}`, the cloud's points
  not on one line; their rigid fit (Horn's closed form: the unit
  quaternion of the largest eigenvalue of the pairs' 4 × 4 matrix) is the
  start.

The best fit (`best_fit`, true; iterative closest points) then matches
each point with the target's nearest one, leaves out those farther than
`max_distance` (mm; when left out, the round's mean distance and three
standard deviations, at least 1 µm: not a share of the median, which
drops to nothing when part of the cloud fits first and would leave the
rest out for good) and moves the points by the rigid fit of the rest,
until the root mean square changes by less than 1e-7 of itself or 1 µm
(`converged`, "settled") or `max_iterations` rounds (200, at most 1000).
With `best_fit` false only the start is applied (pairs or the shape; the
cloud placed where it is with no best fit is refused, "nothing to
align"). At most `max_samples` of the cloud's points take part (20 000,
from 3 to 1 000 000; every n-th of a larger cloud), and only those in
`region` (`{"min", "max"}`) when given. A full import is aligned by its
display sample.

| Command | Fields | Result |
|---|---|---|
| `align_point_cloud` | `name`, `body` with `faces`, or `target_cloud`; `start`, `pairs`, `best_fit`, `region`, `max_distance`, `max_iterations`, `max_samples` | `motion` ({`linear` row by row, `translation`}: the cloud's motion in the design), `rms_mm`, `mean_mm`, `max_mm` (the distances of the points matched, after it), `matched` and `sampled` (points), `iterations`, `converged`, `best_fit`, `pairs_rms_mm` (with pairs: their root mean square distance after the motion). The motion goes into the cloud's placement (taken into its component's coordinates), as `move_point_cloud`'s does: undo step `Align PointCloud1`, none when it moves nothing |

| Query | Fields | Result |
|---|---|---|
| `point_cloud_alignment` | as `align_point_cloud` | the same; the cloud stays where it is |

Refusals: no target or both ("give what the cloud is aligned to: a `body`
or a `target_cloud`, one of them"), faces with a cloud target or of a mesh
body, a cloud aligned to itself, fewer than 3 points (in the region),
fewer than three pairs or pairs on one line, and no overlap: fewer than 3
points within the round's distance of the target ("the cloud and the
target do not overlap: 0 of 454 points have a point of the target within
1.000 mm; move the cloud near the target first or pick point pairs").

Tests (`point_cloud_tools/tests.rs`): a cloud moved and turned aligned
back by pairs and the best fit to its original and to a box's triangles,
a half turn found by the shape, the refusals.

### Filter a point cloud

A new cloud of the points a filter keeps, in the same component and
placement, its points and colours those of the cloud it came from (moved
by the smoothing), named `new_name` (`<name> Filtered` or the next free
`<name> Filtered (2)` when left out; a name taken is refused). The cloud it
came from is kept, hidden in the same undo step unless `keep_shown`. The
parts, each optional (at least one), run in this order:

| Field | Value |
|---|---|
| `crop_box` | `{"min", "max", "inside"}`: the points in the box kept (`inside` true, the default) or taken out |
| `lasso` | `{"normal", "points", "inside"}`: a polygon (at least three points) on a plane whose normal points to the viewer; a point is inside when it lies inside the polygon seen along the normal (even-odd rule) |
| `statistical` | `{"neighbors" (16, 1 to 200), "ratio" (2)}`: a point whose mean distance to its nearest neighbors is more than `ratio` standard deviations above the mean of those distances over the cloud goes |
| `radius` | `{"radius" (mm), "neighbors" (4)}`: a point with fewer than `neighbors` other points within `radius` goes |
| `smooth` | `{"neighbors" (16, 3 to 200), "passes" (1, 1 to 20)}`: each point moved onto the plane fitted to its nearest points (their covariance's smallest eigenvector), `passes` times |

| Command | Fields | Result |
|---|---|---|
| `filter_point_cloud` | `name`, `new_name`, `keep_shown`, and the parts above | `name` (the new cloud's), `count`, `from` (the cloud's points), `cropped`, `statistical`, `radius` (points each took out), `smoothed` (points moved), `largest_move_mm`, `sampled` (the size of a full import's sample, 0 otherwise). Undo step `Filter PointCloud1` |

A filter that leaves no point, or too few for its neighbors, is refused.

Of a [full import](#full-imports-of-every-point), a filter with only
`crop_box` and/or `lasso` reads every point a chunk at a time (with a
kept-inside box only the chunks whose box meets it) and makes a new full
cloud; one with outliers or smoothing works on an even sample of at most
20 000 000 points and makes a cloud kept in the design (`sampled` gives
the sample's size).

Tests (`point_cloud_tools/tests.rs`): outliers of a sphere's points taken
out with every point of the sphere kept, noise smoothed, crops, the
refusals.

### Reconstruct a mesh from a point cloud

A closed mesh of a cloud as a new mesh body (a base feature, its body
`<name> Mesh`, `source` the cloud's name) in the cloud's component, of
the points in that component's coordinates (a cloud of more than 500 000
points thinned evenly; a full import's display sample). The mesh tools
then work on it. The steps (`point_cloud_tools/reconstruct.rs`):

1. each point's normal: the direction of least spread of its `neighbors`
   nearest points;
2. the normals oriented alike: from the highest point, whose normal
   points up, along a minimum spanning tree of the neighbors, the most
   parallel first;
3. a signed distance on a grid of cubes, `detail` cubes along the cloud's
   longest side and three more round its box: at each grid point the
   distances from the tangent planes of the 8 nearest points (negative
   behind them), weighted by exp(-(d² - d₀²) / r²) for a point's distance
   d beyond the nearest one's d₀, r two of the points' usual spacings (a
   face's plane itself; a sharp edge rounded a little, where the nearest
   point alone leaves ripples and bubbles); a grid whose boundary is
   mostly negative is turned over, and the boundary is outside;
4. its zero level meshed by marching tetrahedra (each cube cut into six
   along its main diagonal, alike in every cube): closed and manifold, the
   triangles facing outwards;
5. shells with more than a fifth of their corners farther from every point
   than two cubes (or three times the points' usual spacing) left out:
   surfaces guessed where there are no points; and shells under four
   cubes across (the diagonal of their box) left out as bubbles.

| Command | Fields | Result |
|---|---|---|
| `reconstruct_point_cloud` | `name`, `detail` (64, 8 to 256), `neighbors` (12, 3 to 100) | `feature`, `body`, `body_name`, `points` (used), `vertices`, `triangles`, `cell_mm`, `shells`, `dropped_shells` (away from the points), `small_shells` (bubbles under four cubes across), `closed` (every edge shared by two triangles, once each way), `volume_mm3`, `mean_deviation_mm` and `max_deviation_mm` (the cloud's points' distances from the mesh, of at most 20 000). Undo step `Reconstruct PointCloud1` |

Refusals: fewer than 20 points (or not more than `neighbors`), points at
one place, and points that enclose no volume ("the points enclose no
volume at this detail (a flat scan, or one open on too many sides): the
surface would be guessed where there are no points").

Tests (`point_cloud_tools/tests.rs`): a sphere's and a box's points
rebuilt as closed meshes within 0.1 and 0.6 mm of the shapes, the
refusals.

### Survey point clouds

A survey scan of many gigabytes comes in whole or thinned without being
read into memory ([streamed](#point-clouds)), keeps every point on disk
with All Points, and gives editable contours and terrain volumes from
every point.

| Command | Fields | Result |
|---|---|---|
| `extract_contours` | `name` (the cloud), `interval` (mm, more than zero), `cell` (mm, more than zero), `base` (mm, 0), `tolerance` (mm; a quarter of the cell), `boundary` (a polygon of `[x, y]` in the design's XY plane, mm) or `profiles` (`[{"sketch", "region"}]`, [sketch profiles](#boundaries-of-sketch-profiles)); the whole cloud without either | `sketches` (`sketch`, `elevation_mm`), `lines`, `segments`, `low_mm`, `high_mm`, `points` (read in the grid), `cells`, `filled`. One undo step `Extract Contours` for all |

| Query | Fields | Result |
|---|---|---|
| `terrain_volume` | `name` (the cloud), `cell` (mm), `datum` (mm, 0), `boundary` or `profiles` (as `extract_contours`'s) | `above_mm3` (cut: heights above the datum times the cell's area), `below_mm3` (fill), `net_mm3`, `area_mm2`, `cells`, `empty_cells` (inside the boundary without a height, left out), `filled_cells`, `low_mm`, `high_mm`, `points`, `name` |

**The ground's grid.** Every point the cloud keeps, taken into the
design at the marker (Z up), goes into a grid of `cell` (at most
8 000 000 cells: "an analysis cell of … mm makes about … cells over the
area, more than the 8000000 worked on: choose a larger cell"); a cell's
height is its points' mean, a cell without points with points in at
least half its eight neighbours takes their mean (three rounds). The grid
keeps the whole cloud's cells (from its box's lowest corner) whatever
the boundary. The cell is the analysis' resolution, independent of the
display sample.

**Extract Contours.** For each level `base + k * interval` strictly
between the lowest and highest heights (at most 200), marching squares
between the cells' middles give the contour, thinned within `tolerance`,
as a sketch on a horizontal plane at that elevation in the root
component, named `Contour <elevation> mm`, its lines the sketch's own. A
refusal or a cancel takes everything back. No level crossing the ground:
"no contour elevation falls between the ground's lowest and highest
heights: choose a smaller interval".

**Terrain Volume** is a query, run as a model job over MCP. It sums over
the cells whose middle is inside the boundary (every cell with a height
without one); exact for a ground flat within each cell. Refusals: a cell
that is not more than zero, a boundary of fewer than three points or one
that misses the cloud ("the boundary does not meet the point cloud", "no
cell inside the boundary has points: …").

#### Boundaries of sketch profiles

`extract_contours` and `terrain_volume` take `"profiles": [{"sketch",
"region"}]` (as Extrude's) instead of a `boundary` polygon ("give the
boundary as points or as sketch profiles, not both"):

```json
{"query":"terrain_volume","name":"Survey","cell":500,
 "profiles":[{"sketch":"F4","region":"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}
```

Each profile's loops go through its sketch's frame and its component's
first placement into the design and are seen from above (Z left out),
curves followed within a twentieth of the cell. A cell is inside when its
middle lies in a profile, inside its outer loop and outside its holes;
several profiles add up. A reference takes every region it means now: a
whole sketch text (`r{t<n>}`) each of its letters, the openings in them
left out. Refused in words: a sketch that is not in the
design or no sketch, a profile its sketch does not have (or a sketch
suppressed or after the marker: "the boundary's sketch profile is not
found: …"), a profile that "encloses no area seen from above" (on an
upright plane), one with a periodic spline ("the boundary's profile has
a closed spline, which a boundary does not take: …"). The other refusals
are the polygon's.

#### Full imports of every point

`insert_point_cloud` with `"all_points": true` keeps every valid point
and its colour in a point data file (`point_cloud_store`): chunks of
65 536 points, each from its own double-precision origin as f32 with its
box, and a display sample of at most `display_points` points, every
2^k-th point. A refused or cancelled import removes the file it was
writing. The answer's `stored` is true. Unsaved, the files are in
MitCad's point data folder (the user's cache, `MITCAD_POINT_DATA_DIR`,
or `point_cloud_store::set_data_dir`).

#### Point data beside the design file

In the design file a full import has no `points` and `colors` but
`data`: `{"id", "count", "colored", "bytes", "low", "high"}`. Saving
puts each file into `<design name>.points` beside the design file (a
hard link or a copy) before the design file is written; opening finds
it there (else where it was last seen), so the design opens after the
scan file has gone. A file found nowhere opens the cloud without its
points and warns: "the points of point cloud <name> are missing: the
folder <design name>.points is not beside the design file; the cloud is
kept and shows its points again when the folder is back"; reading its
points is refused: "the points of point cloud <name> are missing: the
folder of the design's points (its name and .points) is not beside the
design file". A MitCad build that does not know the `data` field refuses
such a design.

#### Point data files no design needs

Every copy of a cloud's `data` record (in the design, its undo steps, a
job's copy) holds its point data file in the process; while held, the
file in the point data folder is open with a shared lock.
`point_cloud_store::sweep(recovery, grace)` removes the files of the
point data folder (`<id>.mcpoints`, unfinished `<id>.mcpoints.partial`)
that no process holds (an exclusive lock can be taken), that no file of
the recovery folder names (unsaved work an autosave keeps for recovery),
and that this process released or that were last written `SWEEP_GRACE`
(one hour) ago or more; a file beside a design is never touched. The
application sweeps at its start, after a window's design is replaced or
closed and at its end (`sweep_point_data` of the bridge, its recovery
folder given), logging `Point data swept: 1 file(s), 3.6 MB removed`.
The rest of the process (the CLI, the MCP server) leaves its released
files to the application's next sweep, after the grace time.

#### Point data folders in projects

A project's recommended `.gitignore` lists `*.points/`, so the point
data folders beside its designs are not versioned or synced
(`Project::init` adds the missing line when a project is made or gets a
remote); the project's tree and other files leave out folders named
`*.points` in any project (`core/vcs/src/projects/files.rs`,
`is_point_data_folder`).

#### Tests of survey point clouds

`core/model-leaves/src/point_cloud_store.rs` (every point and colour round trip
far from the origin, the display sample, a sample, a region's chunks, an
unfinished file removed, a damaged one refused, placed beside a design
and found there), `point_cloud_tools/terrain.rs` (grid, means and
filling, volumes inside a boundary, levels, contours of a peak and a
slope, thinning, a boundary with a hole and a second region),
`document/point_cloud_terrain.rs` (a survey fixture with a mound, a pit
and a stockpile the display sample misses: Terrain Volume exact to 1e-6
m³ per m³ over the whole cloud and a boundary; Extract Contours at
0/500/1000/1500 mm, the 1500 mm contour the stockpile's, one undo step),
`core/model-tests/analysis/src/survey_point_cloud_tests.rs` (a full
import from a path, saved and reopened after the scan file is moved,
volume, contours and a crop on the reopened design; a damaged file and a cancel leaving the design and the data folder
as they were; Terrain Volume and Extract Contours inside a ring profile,
recomputed; the refusals; an unsaved full import swept, a saved one
keeping its copy beside the design, orphans swept unless recent, named
by an autosave or held),
`core/model-tests/analysis/src/survey_large_file_tests.rs` (a generated
coloured PLY of 10 million points, larger than the test's cap of
128 MiB, inserted with Most Points 500000 and with All Points while the
test thread's memory stays under the cap, every valid point and colour
read back), `core/vcs`
`point_data_folders_stay_out_of_the_project`, and
`tools/ui-survey-point-clouds-test.sh`.

## A part's import stage by stage

The report of a part's import of its stored bodies gives the time of
each stage, not only of the builds (each body's `steps`), and the
conversion checks each offset once.

- `import_ipt` of a part's stored bodies (no design, or `bodies_only`)
  has `stages`: the seconds of each stage, adding up to `total`, the
  time from opening the file to the report: `read` (the file and its
  B-rep records), `converted` (the ASM data parsed and converted to the
  neutral model, `core/asm`), `history states counted`, `handed over`
  (each body's data handed to the builder), `built` (the builds; each
  body's `steps` break this down), `meshes`, `added` (the base features),
  `appearances`, `units, properties and material`, `hidden` and, with a
  `reference`, `reference compared`. `offsets` gives the offsets the
  conversion made from their definition:
  `surfaces` and `curves` made on them, `checks` (different offsets
  checked against their definition), `reused` (checks answered by the
  same offset's earlier check) and `seconds` (the checks' time, part of
  `converted`). `seconds` (`read`, `build`) is kept besides.
- `import_iam`'s `part` has `stages`, the part's `stages` with `outside`
  (the part's `seconds` less their total: making the part's document and
  the report's text), and `offsets`; both null for a replayed part.
- The converter checks each offset against its definition once per body
  (`Ctx::offset_from_definition`, `Ctx::offset_on_definition`): a face's
  offset surface and the copies of it that the curves of its edges carry
  (an intcurve carries its own copy of the surface) share one check, which
  evaluates the approximation, the support and their normals at nine
  points; an extrusion support is searched along its profile at 512
  samples per point, each sample's distance once. A check answered by an
  earlier one gives the same surface and the same map of parameters.
- The neutral model's B-spline curves and surfaces are evaluated from
  the points of the span at the parameter only (`brep::de_boor_span`):
  the same arithmetic on the same points as over all points, so the same
  values bit for bit, without making every point of a large
  approximation homogeneous at each evaluation.
- The stored-body build names its repairs after healing apart:
  `healed again: seams` (healing split a face across its seam; the body
  is built again with those seams where healing does not cut them, taken
  when that keeps the faces as built and is valid), `checked: touching
  or crowded` (wires touching at a vertex or edges of more than two faces
  before healing: the healed body is checked) and `healed again:
  touching or crowded` (it was not valid: built and healed again without
  those repairs, taken when valid and of the same volume). `healed again`
  keeps the rest (finding the split faces; the repairs of a body still
  invalid after orienting). Each runs only on its condition, and the
  body's `steps` show the time of each; a repair
  whose result is not taken (no note in the body's `messages`) is the
  one to look at.

Tests: `core/asm` unit tests `span_evaluation_is_the_full_evaluation`
(curves and surfaces, polynomial, rational and periodic, at knots and
past the ends: bit for bit as over all points) and
`offsets_are_checked_once_in_a_conversion`; `core/tests/test_exchange.cpp`
(`import_ipt`'s `stages` and `offsets`; `import_iam`'s part `stages` with
`outside`) and `core/tests/test_brep_import.cpp` (the cube runs neither
repair).

## XT import

`{"cmd": "import_xt", "path": "bracket.x_t", …}` (C++
`Document::command`, or `Document::import_xt(path, json)` for the report
alone) imports an XT file: the text form (`.x_t`) or neutral binary
(`.x_b`), with or without the block of `**`-lines a file begins with
(`core/ffi-imports/src/xt_import.rs`; the reader is
[core/xt](../../../xt/README.md), `XtFile::read`).

- **Bodies:** a file whose root is a body, or a partition of bodies:
  every body read and built by the B-rep builder of the imports
  (`build_xt_bodies`, shared with the `.sldprt` import: each body on a
  thread of its own under the kernel's time limit, exact B-rep, never a
  mesh), one base feature named after the file (source the file's name).
  A body's colour is its colour attribute, else the colour most of its
  faces have; faces of other colours get face appearances (when every
  stored face was built). One undo step.
- **Assembly:** a file whose root is an assembly: each part it instances
  a component, imported once (a body part's body its base feature, a
  sub-assembly's instances placed in it), each instance an occurrence at
  its transform (`x' = (R x + t) * scale`, metres become mm; one that is
  not rigid is placed at the origin with a warning). One undo step.
- **Names:** a body's, part's or assembly's name attribute
  (`SDL/TYSA_NAME`), else the file's stem (`<stem> n` for several bodies;
  `<stem> n` for the n-th part of an assembly).
- **Refused, in words:** a file that is no XT data, data in a
  machine-dependent binary form (`not neutral binary XT data (a
  machine-dependent binary form)`), a transmit of the changes between two
  states of a model, damaged data; data of a modeler version no file has
  been checked to read names that version (`XT data of modeler version
  N, which this import does not read`).
- **Checks** (`checks`, `pass`): bodies stored, every body built, every
  solid valid, each body's box holding its own geometry; for an assembly
  also every instance placed.
- **Report** (`report`): `file`, `format` (`xt`), `form` (`text`,
  `binary`), `modeller_version`, `schema`, `transmit` (`part`,
  `partition`), `assembly`, `nodes`, `bodies` (as the `.sldprt` part's,
  with `colour`, `coloured_faces` and, in an assembly, `component`),
  `components` (`name`, `kind`: `part` or `assembly`, `component`,
  `occurrences`), `occurrences` (`name`, `component`, `parent`,
  `instance_name`, `rows`: the placement in mm), `sub_assemblies`,
  `bounds`, `checks`, `pass`, `warnings` (each body's geometry not read
  as `<body>: not read: <what>`, a body not built or not valid, an
  instance not placed), `items`, `outcomes`, `notices`, `seconds`. The
  command's result: `file`, `format`, `notices`, `report`.
- **Options:** `text`, `report_path`.

`mitcad-cli import-xt <file> [--save] [--report] [--json] [--check]`;
`--write-test <folder>` writes the import's test files
(`xt_write_test_files`). File › Open and Import take `.x_t` and `.x_b`
in either case (`FileKind::Xt`).

Tests: `core.xt` (`file_tests.rs`: the cube and the cylinder in the text
form and in neutral binary read to the same nodes, a version-13 cube
too, whose text form has no user field size; the text form's
tokens as the format reference writes them; machine-dependent data
refused in words; an assembly's structure, transforms and names; a face
on foreign geometry an issue), `cli.import_xt_text` and
`cli.import_xt_assembly_x_t`
(`tools/cli/ctests/import-xt.cmake`: the test files through OCCT),
`cli.import_xt_version_13_text_reported` (a reported text file of the
version-13 schema: an assembly of one part, one solid of 305 faces),
`app.unit` `file_formats` (the filters).

## A quote package for a service

`export_quote_package` writes one Zip of what a manufacturing service's
online quote needs of the bodies:
`{"cmd": "export_quote_package", "path": "vise.zip", "bodies": ["Jaw"],
"process": "machining", "formats": ["step", "pdf"], "max_bytes":
100000000}`. It is not an undo step and changes nothing in the design.

| Field | Meaning |
|---|---|
| `path` | the `.zip` file, written over; whole or not at all |
| `bodies` | the bodies to send, by uid or name, each once |
| `process` | `machining` (the default): solids; `sheet_metal`: sheet-metal bodies, with their Flat Patterns |
| `formats` | the formats the service takes, of `step`, `pdf` and `dxf`; all three when left out. `step` is required |
| `max_bytes` | the Zip must be smaller than this; no limit when left out |
| `title` | the title of a drawing that has none, as `export_drawing`'s |

**The files**, in this order in the Zip:

- a STEP file of each body, in millimeters, in its own component's
  coordinates: a body placed many times is one part. It is named after
  the body; characters that file systems refuse become dashes, and a
  second body of the same name gets `Jaw (2).step`;
- with `sheet_metal` and `dxf`, each body's Flat Pattern as DXF
  (`export_flat_pattern_dxf`) in millimeters, named as its STEP file;
- with `pdf`, the drawings of the bodies. A sheet goes along when its
  views show at least one of the bodies and no other body, and none is a
  view of another design. When every sheet of a drawing does, the drawing
  is one PDF, else each such sheet is one. The only PDF of one body is
  named as its STEP file (`Jaw.pdf`); one of several is `<body> <drawing>`
  and a drawing of several bodies `<drawing>`, with the sheet's name after
  it for a sheet written alone. Cut sheets are not sent.

**Refused in words**, and then no file is written: no body, an open
surface, a mesh, an empty body, with `sheet_metal` a body that is not sheet
metal (each with the body's box as the place), and a Zip that would not be
smaller than `max_bytes`.

**The answer:** `path`, `size` (bytes) and `files`, each with its `name` in
the Zip and its `kind`: `step` and `flat_pattern` with `body`, `drawing`
with `drawing` (uid) and, for a sheet written alone, `sheet` (index).

Which service it is the model does not know: the application's table of
services gives the process, the formats and the limit
([Send to a manufacturing service](../../../../app/COMMANDS.md#send-to-a-manufacturing-service)).

Code: `core/model-api/src/quote_package.rs`. Tests:
`core/model-tests/files-exchange/src/quote_package_2043_tests.rs` (the
files and their names, which drawings go along, the refusals, the limit)
and the UI test `send-to-service` (a real Zip's contents).

## An import that runs out of memory

An import reads a file that may need more memory than the system has
left. Every import runs under a memory guard, whatever process runs it
(the application, its import process, `mitcad-cli`, the MCP server). It
measures the process against its limits and against the memory the system
has left, every 0.02 s; the memory is low at 85 % of the tightest limit,
or from 50 % on when it grows so fast that it would get there within
0.1 s. What an import does then:

| Import | Low on memory |
|---|---|
| `import_f3d`, `import_ipt`, a `.sldprt` part's feature history, a part of an `.iam` assembly | gives single items up: they take the file's stored bodies |
| `import_ifc`, `import_rvt` | stops before the next element; the elements before it stay |
| `import_dwg`, `import_3dm`, `import_sldprt` (a part's bodies, an assembly), `import_xt`, `import_par`, `import_fcstd`, `import_solidcraft`, `import_iam`, `locate_missing_file` | stops at its next step and is taken back as a whole |

An import that is taken back fails with `the file could not be imported
because it needs more memory than the system has left: the import was
stopped at <memory in use> before the system would end the process, and
the design is as it was before the import`. No undo step of it stays, nor
one for Redo; Redo offers the steps it offered before the import. The
component of a missing file stays empty and marked. The same holds for a
`locate_missing_file` that fails part way for another reason.
Reading the file itself is not interrupted: the import stops after it.

In an array of commands with an import among them, the other commands run
under the guard of the model commands, as they do alone.

Code: `mitcad_import_base::whole_import`, `Document::guarded_import`
(`core/ffi-imports/src/guarded_import.rs`). Tests: `core.import-base`
(`whole_import`), `core.import_memory.start`, `.half_way`, `.array` and
`.layout` (the document's commands), `cli.import_memory_low_sldprt`,
`cli.import_memory_low_iam` and `cli.import_fcstd` (imports in `mitcad-cli`), and the UI test `sldprt-import` (Locate
Missing File in the application).

## .par, .psm and .asm import

`{"cmd": "import_par", "path": "bracket.par", …}` (C++
`Document::command`, or `Document::import_par(path, json)` for the report
alone) imports a `.par` component, a `.psm` sheet metal component or an
`.asm` assembly (`core/ffi-imports/src/par_import.rs`; the reader is
[core/par](../../../par/README.md)). Geometry and structure only: no
feature history.

- **Component:** every solid and surface body as it was last saved, built
  by the B-rep builder of the imports (`build_xt_bodies`, as the
  [XT import](#xt-import)'s), one base feature named after the file. Each
  body has its name in the file, else the file's stem; its colour and its
  faces' other colours; a body hidden in the file is hidden. The material
  is set when MitCad has one of its name, else a warning names it. Sheet
  metal comes in as it is folded; a stored flat pattern is no second body.
- **Assembly:** each linked file a component, imported once; a
  sub-assembly's components inside it; each reference an occurrence at its
  placement (metres become mm). Hidden references are hidden, suppressed
  ones left out. A placement that is not a move and a turn alone is left
  out with a warning. An assembly inside itself is left out there, with a
  warning. One undo step.
- **Linked files** are found as a `.sldasm` assembly's: one chosen in
  `files`, else where it was saved, else from the assembly's folder as
  both were saved, else beside it, else by name in its folders and in
  `search_paths`. One that is not found is an empty component marked with
  its saved path, which `locate_missing_file` fills.
- **What does not come in** is in `warnings`, each said once: the feature
  history, a flat pattern, the assembly's relationships, its own features;
  and by its name every body or file that does not read, and a see-through
  body, which comes in opaque.
- **Refused, in words:** another kind of file with the ending, a family of
  assemblies, damaged or cut files, and a component whose file keeps
  changes later than its bodies (the bodies would be an older state). The
  import has been tested with files of version 219; where a file of
  another version does not read, the message names both versions.
- **Checks** (`pass`). A component's (`checks`): bodies stored, every body
  built, every solid valid, each body's box holding its own geometry. An
  assembly's: no file missing or failed, no reference left out, every body
  built, every solid valid, and each component's bodies within the box the
  assembly stores for them (`boxes`: `compared`, `agree`).
- **Report** (`report`), a component's: `file`, `format` (`par`, `psm`),
  `release`, `modeller_version`, `material`, `flat_pattern`, `bodies` (as
  the XT import's), `hidden_bodies`, `built_bounds`, `bounds`, `checks`,
  `pass`, `items`, `notices`, `warnings`, `seconds`. An assembly's:
  `file`, `format` (`asm`), `release`, `occurrences` (counts: `placed`,
  `hidden`, `suppressed` and those left out), `placements`, `files` (each
  linked file: how it was found, its outcome and its `report`), `parts`
  (`files`, `imported`, `missing`, `failed`), `assemblies`, `bodies`
  (`stored`, `built`, `solids`, `valid`), `boxes`, `pass`, `notices`,
  `warnings`, `seconds`. The command's result: `file`, `format`,
  `notices`, `report`.
- **Options:** `text`, `report_path`, `search_paths` (`search`), `files`
  (a saved path or a file name to the file to use), `list_files` (an
  assembly's linked files and how each is found, importing nothing) and
  `own_folder` (linked files only from the assembly's own folder and the
  folders in it; the MCP server's `model_import` sets it).

`mitcad-cli import-par <file> [--save] [--report] [--search <folder>]
[--json] [--check]`; `--list-files`; `--write-test <folder>` writes the
import's test files (`par_write_test_files`). File › Open and Import take
`.par`, `.psm` and `.asm` in either case (`FileKind::Par`).

Tests: `core.par` and `core.xt` (the readers), `cli.import_par_*`
(`tools/cli/ctests/import-par.cmake`: the test files through OCCT),
`cli.par_reported_components` and `cli.par_reported_assembly` (reported
files, against volumes, boxes and a distance worked out apart from
MitCad; skipped without them), `app.unit` `file_formats`, and the UI test
`par-import`.

## Preserve parametric history

The imports of designs with a history take the option `"preserve_history":
true` (`mitcad-cli … --preserve-history`; File › Open and Import ask,
*Import Design*). Left out or false is *Preserve geometry*, each import as
its section says.

```json
{"cmd": "import_f3d", "path": "part.f3d", "preserve_history": true}
```

A feature that does not build here, or not to the file's result, stays at
its place in its component with its definition, its parameters and their
expressions, and so do the features after it. No body stored in the file
takes the place of a result: not for an item, not when an item is tried
again, not after a stop, a time limit or a geometry kernel that did not
return, and not at the end. The stored bodies are only compared with, and
tell what a feature's picks are. Those a file has without a history (its
base features, pasted or derived bodies of a design that is not at hand,
plain shapes) come in as always.

| Outcome of an item | What is in the timeline |
|---|---|
| `parametric` with the note *kept with its definition …* | the feature, built; its result is not the file's, or was not compared because an item before it is not the file's |
| `failed` (`kept` in a `.solidcraft` report) | the feature with its error, `row_status` `error`; `counts` has them |
| `skipped` | a suppressed `placeholder` with the item's name and the reason: no definition could be read, or the item was not tried |

- **A pick that is not in the design** is written as the face or edge it
  will be once the failed feature builds, where that can be told (the face
  a rounding or bevel makes, or a face the feature made on the stored
  bodies). Else it is a name that no geometry has: the feature fails, says
  that the input is missing, and takes no face or edge near it. `edit_feature`
  gives it another.
- **Repair** with `edit_feature` or `set_parameter`: the features that
  depend on the repaired one are evaluated with it. The import is one undo
  step as always.
- **The report** has `history_preserved` true.
- **Not with** `no_fallback` (one leaves the failing items out, the other
  keeps them): refused. `bodies_only` and `no_history` import no history,
  and it has no effect with them; the command line refuses the pair.

| Import | |
|---|---|
| `import_f3d` | passed on to the documents the design refers to |
| `import_ipt` | as `import_f3d` |
| `import_iam` | implies `history`; a part whose replay fails as a whole stays an empty component, its file `failed` with the reason |
| `import_sldprt` | a part: the history is kept whatever it gives, a feature that is not translated a placeholder; without a feature tree that can be read, and for an assembly's parts, the stored bodies come in and a warning says so |
| `import_fcstd` | an object whose definition fails or differs keeps the reading closest to the stored shape |
| `import_solidcraft` | the file stores no bodies: a feature that fails stays active in place of a suppressed placeholder |

Code: `core/import-replay/src/preserve.rs` (`.f3d`, `.ipt`, `.sldprt`),
`core/import-fcstd/src/preserve.rs`, `core/import-solidcraft/src/preserve.rs`.
Tests: `core.import` (`preserve_history_7372_tests`), `core.import-fcstd`,
`core.import-solidcraft`, `cli.preserve_history`,
`cli.import_iam_preserve_history` and the UI test `preserve-history`.

## Annotations in STEP AP242 files

The design's [annotations](drawing-annotations.md#annotations) go into a
STEP AP242 file and come in from one: dimensions with their tolerances
and fits, datums, feature control frames and notes, as data tied to the
faces and edges they are about, so that a machine tool's, an inspection's
or another design program can read them, and each as a picture of itself
for programs that only show them. AP214 has no entities for them.

### Writing them

`export` with `"schema": "ap242"` writes the annotations the design shows
unless `"annotations": false`; `"hidden_annotations": true` adds those it
hides. Without annotations (none in the design, or `false`) the file is
the one it always was. For another schema or format `"annotations": true`
is refused; an AP214 file of a design that shows annotations says in
`warnings` how many are not in it. `mitcad-cli export … --schema ap242
[--annotations shown|all|none]`; MCP's `model_export` takes `schema`,
`annotations` and `hidden_annotations`; in the application File › Export
has **Include annotations** and **Include hidden annotations**.

```json
{"cmd": "export", "path": "bracket.step", "schema": "ap242"}
→ {"path": "bracket.step", "format": "step", "bodies": ["F2.b0"],
   "annotations": {"written": 4, "names": ["Height", "Bore", "DatumA", "Position"],
     "hidden": ["Note2"], "rolled_back": [], "broken": [], "not_exported": [],
     "not_data": [{"name": "Overhang", "reason": "two_components", "picture": true,
                   "text": "Overhang: in the file as a picture only, as …"}]},
   "warnings": ["an annotation is left out: it is hidden in the design", …]}
```

- `written` and `names`: those that are data in the file.
- `hidden`, `rolled_back` and `broken` (`name`, `reason`): not in the
  file. A frame under a hidden dimension is hidden.
- `not_exported`: about a body that is not among the ones exported.
- `not_data`: the others, each with why (`reason`) and whether its
  picture is in the file: `construction` (about a plane, an axis or a
  sketch), `two_components` (its picks are in two components: data ties an
  annotation to one part), `pick_not_written` (the face, edge or point has
  no entity of its own in the file), `datum_missing` (a frame's datum has
  no label in the same component) and `kind_unknown`.
- `warnings` says the same in words, counted where they are many.

Every occurrence has its own annotations at its place: a component placed
several times is one part in the file while its places have the same
annotations, and one with annotations of its own a part of its own. The
picture is the annotation as the view draws it, its lines and its texts
as strokes in its plane. Named views that show annotations of the
design's own bodies are written as saved views with them.

### Reading them

`import_file` brings the annotations in on the faces and edges of the
imported bodies, in the import's undo step, unless `"annotations":
false`; from MitCad's own files and from other programs'. The query
`file_structure` answers `annotations` true for a STEP file that has some
as data. `mitcad-cli import … [--annotations all|none]`; in the
application the import asks. Design files imported earlier do not change.

```json
{"cmd": "import_file", "path": "bracket.step"}
→ {…, "annotations": {"added": 5, "names": ["Height", …],
     "kinds": {"diameter": 1, "note": 2, "offset": 2}, "as_notes": 1, "disagree": 1,
     "left_out": 0, "pictures_only": 2,
     "remarks": [{"name": "Height", "text": "the file gives 20.25, the geometry measures 20"},
                 {"text": "2 pictures of annotations have no data in the file and did not come in"}]}}
```

- A value that the geometry does not have (compared at the file's
  decimals, else at three) stays as the file gives it, counts in
  `disagree` and is marked as an own text that disagrees is
  ([`annotations`](drawing-annotations.md#annotations-1)); its tolerance is
  written after it. A dimension with two sizes and no value of its own
  keeps the two sizes.
- What the design has no kind for comes in as a note with its words
  where it is, counted in `as_notes`; what has no place is in `left_out`.
- A datum whose letter the design has already takes a free one, and the
  frames that refer to it follow.
- Pictures without data are counted in `pictures_only`, not drawn.
- `remarks`: whatever came in otherwise than the file has it, or did not:
  `name` (none for a count) and `text`.

### Annotations as STEP data, kind by kind

| Annotation | In the file | Back in the design |
|---|---|---|
| A length between two picks | data: `DIMENSIONAL_LOCATION` with its value; which measure it is (offset, distance of axes, along X …) in the description | the same kind |
| An angle | data: `ANGULAR_LOCATION` | the same |
| A radius, a diameter | data: `DIMENSIONAL_SIZE` `radius`, `diameter` | the same |
| Symmetric and unequal deviations | data: `PLUS_MINUS_TOLERANCE`, each with its sign | the same |
| Two limits | data: the items `upper limit` and `lower limit` beside the nominal value | the same |
| An ISO 286 fit | data: `LIMITS_AND_FITS` (class, grade, hole or shaft) and its deviations | the class; one whose deviations in the file are not the class's comes in as words after the value |
| Decimals of a value | data (`NR2`), in millimetre files and not of angles | the same |
| Own text before, after or in place of the value | text: a descriptive item of the dimension | the same |
| A datum | data: `DATUM_FEATURE` and `DATUM`, one per letter and part | the same |
| A feature control frame, each of the 14 characteristics | data: the characteristic's tolerance entity, Ø as a cylindrical zone, Ⓜ and Ⓛ as its modifiers, the datums in order in a `DATUM_SYSTEM`; under a dimension tied to it | the same |
| A hole callout | data: its diameters, depths and angles as sizes of the hole's faces; the thread as text | its diameters as dimensions; depths, the countersink's angle and the thread as notes |
| A note, a material note, a process note | text: `semantic text` of the faces it points at | a note |
| Every one of them | picture: tessellated lines in an annotation plane | not read |
| A named view with annotations | a camera with the annotations it shows | not read |

From other programs' files also come in as notes, with their words: a
size with a name of its own (a thickness, a curve length, a hole's
depth), a frame with what the design's frames have no place for (a
modifier of a datum, a common datum A-B, a projected or unequal zone, a
unit area, the lower line of a composite tolerance), and a count such as
`2X` that the file has as a note. Surface texture and weld symbols are
not written: in a design they are drawing symbols, not annotations of the
model.

What is not kept: the plane, the place of the text and the colour (an
annotation that comes in stands where a new one would); whether a fit's
deviations are shown; the faces beyond the first of an annotation about
several, on one body or more (a face comes before a loose curve), which
`remarks` says; and the other places of a component placed more than
once, whose annotations stand at its first place, also said.

### Annotations in STEP files: code and tests

<!-- mcp: internal -->

OCCT's STEP translators have a mode for them that is not used, neither
way: MitCad makes and reads the entities itself with OCCT's STEP classes
(`geometry/io`). As of OCCT 8.0.1 that mode, writing, does not convert
values, tolerances and places to the file's unit, makes one datum of the
datums of one letter in different parts, writes a runout zone for every
tolerance with a zone's form and the middle of two limits as the nominal
value; reading, it drops the sign of a lower deviation and leaves an
angle's deviations in another unit than its value. Some entities have no
class of their own (a dimension with a datum feature, tolerances of a
unit area without a datum), and a set of items inside a usage is read as
an empty one: those records are read from the parameters OCCT keeps. The
lists OCCT makes of what a tolerance zone and a qualified value refer to
leave out the zone's form and the qualifiers, which the writer adds
itself. OCCT has no classes for AP242's surface texture and weld symbols.

Code: `geometry/io/src/step_annotations_write.cpp`,
`step_annotations_read.cpp`, `core/model/src/exchange/step_annotations.rs`
(which definition an annotation belongs to),
`core/model-api/src/step_annotations.rs` (the design's kinds to the
file's and back, the words), `annotation_pictures.rs` (the pictures).
Tests: `geometry.io.annotations_kinds`, `geometry.io.annotations_tree`
and `geometry.io.annotations_files` (the MBE PMI validation test cases of
NIST, in the public domain and not in the repository, against the counts
the files publish of themselves; skipped without them), `core.exchange`
(`step_annotations_7236_tests`), `cli.step_annotations`, and the UI test
`step-annotations`.

## Export on Save

A design can write its STEP, STL and 3MF on each save, so that the files
are never older than the design. The design keeps which
formats, their options and the folder; in a new design nothing is ticked.

| Command | Fields | Result |
|---|---|---|
| `set_export_on_save` | optional `formats` (all the formats written, each with its options or null: `{"step": {"schema": "ap242"}, "stl": {}}`; `{}` turns it off; left out keeps them), optional `folder` (left out keeps it; null is beside the design) | `on`, `written`, `formats`, `folder` as the query's, `changed`. One undo step, `Export on Save`; no step when nothing changed. Nothing is written |
| `write_export_on_save` | `design` (the design file's absolute path: the files are named after it), optional `project` (its project's folder), `folder` (the folder this computer's user chose), `formats` (only these of the design's), `colors` (3MF, as `export`'s), `written` (what the caller knows of the files, below), `replace` (true, or a list of formats: a file that is there may be replaced, whoever wrote it; default false), `plan` (true: only which files, where) | `files`, `rolled_back`. No undo step |

| Query | Fields | Result |
|---|---|---|
| `export_on_save` | | `on`, `written` (the formats a save writes), `formats` (each with its options), `folder` |

**The options** are those of `export`, without a path or bodies: STEP
`schema`, `unit`, `coordinates`; STL `refinement`, `ascii`, `coordinates`;
3MF `refinement`, `coordinates`, `dialect`, `on_bed`, `center`, `drop`,
`plates` (`one_file`) and `plate`. The bodies are the ones the design shows
(`export` with `visible`), or the plates' with `plates` or `plate`. A format
or an option of a newer MitCad stays in the design and is not written.

**The folder** (`in`): `beside` the design file; `design` with the `path` of a
folder inside the design's own folder; `project` with the `path` of a folder
of its project (empty: the project's own); `computer`, a folder each
computer's user chooses, which the design never names. The paths are
relative, with `/` between names. A path that leads out of the design's
folder or its project is refused by `set_export_on_save`, and by the write
too when a design file has one, also through a link.
A folder kept in the design is made when it is not there; one of this
computer is not.

**Each file** of `write_export_on_save`: `format`, `path`, `signature` and
`status`:

- `written`: also `sha256`, `bodies` (their number) and `warnings`.
- `unchanged`: `written` has the same `signature` for the path, and the file
  is there. The signature covers the shown bodies, their names and looks and
  the options; of a 3MF for a slicer, on the print bed or of print plates
  also the print settings, the plates, the features and the hidden bodies,
  which a plate may hold.
- `foreign`: a file is there that is not the one in `written`, and `replace`
  does not allow it. It stays.
- `failed`: the older file stays. `why` is `folder_not_chosen`, `no_project`,
  `folder_outside`, `folder_missing`, `folder_not_made`, `not_allowed`,
  `disk_full`, `in_use`, `is_folder`, `read_only`, `unfinished`, `export` (the
  bodies cannot be written) or `other`; `detail` is the system's or the
  export's text.
- `stopped`: the application's run was given up. `planned`: with `plan`.

`written` is an object by format: `path`, `sha256`, `signature`, and `replace`
(the user let this file be replaced). A file is written in a temporary folder
beside its place and put there when it is whole. `rolled_back` tells that the
marker is not at the end: the files have what is shown there.

```json
{"cmd": "set_export_on_save", "formats": {"step": {"schema": "ap242"}, "3mf": {}},
 "folder": {"in": "design", "path": "to print"}}
{"cmd": "write_export_on_save", "design": "/designs/Bracket.mitcad"}
```

A save by a command, `mitcad-cli` or MCP writes the design alone. The files
follow when the caller asks: `write_export_on_save` after the save,
`mitcad-cli run … --save <file> --export-on-save` or `document_save`'s
`export_on_save` ([docs/mcp.md](../../../../docs/mcp.md)).

The application writes after a save the user made, on a thread of its own,
from a copy taken right after the design file was written
(`prepare_export_on_save`, `Document::fork_for_export`).

Code: `core/model/src/document/export_on_save.rs`,
`core/model-api/src/export_on_save.rs`. Tests:
`core/model-tests/files-exchange/src/export_on_save_7241_tests.rs`,
`cli.export_on_save` (the files against File › Export's of the same state);
the application's: [the command
note](../../../../app/command-notes/export-on-save.md).
