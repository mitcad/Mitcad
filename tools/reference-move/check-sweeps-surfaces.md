<!-- SPDX-License-Identifier: MIT -->
# Completeness check: sweeps-surfaces

The check of the rewrite of `core/model-api/src/reference/sweeps-surfaces.md`
into one entry per name (mitcad#5299, phase B of mitcad#5290). For each old
fragment of this topic's names, every fact is in the new entry or is listed
here as dropped, with its reason. Old line numbers are those of the topic
file as the move wrote it from `dev` (commit 1863896ff4, "Rebuild the topic
files from dev's reference"); fragments of other topic files are named by
their file and heading. Every ticket number (`mitcad#N`, GitHub and Cloud
report numbers, report folder names) is dropped everywhere and is not
listed again. The rewrite was made in four parts (A: sweep, pipe, coil,
helix, rib and web; B: loft and Surface modelling; C: emboss, knurl,
wrap_body, boundary_fill, midsurface, form; D: patch, stitch, thicken and
the surface features), each checked below.

## Placed when the parts were put together

- The old "Tapers, Emboss offsets and decals on general cones and
  cylinders" facts that are not Emboss's (Extrude's taper and `wrap` on
  such a sketch, decals on general cones and cylinders with the `decals`
  query's `surface`, the 6-degree grid pieces and the two refusals) are in
  `## Surface modelling` > `### Sketches on general cones and cylinders`.
- The old "A free-form face's silhouettes traced without hiding" names no
  name of this topic (drawing views): kept, current behaviour only, as
  `## Silhouettes of free-form faces`, for the drawing-views topic to take.
- The old "The face merge across a closed surface" (booleans) is kept the
  same way, as `## The face merge across a closed surface`.
- The fragments of other topic files that describe this topic's names are
  replaced there by a link to the entry, their headings kept:
  `sketch-3d.md` (Surface Helix), `sketch-projections.md` (Boundary
  Surface's loop; a loft's `profile_curves` section), `sketch-geometry.md`
  (Emboss on a sketch on a curved face; "A loop through several sketches:
  the face's edges on the curves"), `face-features.md` ("Thicken hides its
  surfaces").

## Contradictions decided by the code

### Part A

1. **sweep: varied sweeps along a path with corners.**
   - Fragments: old `### sweep` (165-168): "Twists, tapers, end scales and rails … the path must be smooth, the orientation perpendicular and the sweep not round a whole closed path (otherwise `unsupported: …`)". Old "Sweep Taper Angle along corners and its refusals" (1966-1979): a taper along a path with corners is built.
   - The code: `geometry/src/path_sweep.cpp:2370-2382` refuses varied sweeps only with the parallel orientation and round a whole closed path. Nothing refuses corners: `lofted_sweep` (`path_sweep.cpp:409`) lofts the copies and, per the comment at `path_sweep.cpp:1263`, rounds the corners over. `varied_sweep` (`path_sweep.cpp:1410-1414`) first tries `cornered_taper_sweep` (`path_sweep.cpp:1277`, a taper alone with corners).
   - Written: refused (`unsupported: …`) with parallel and round a whole closed path; at a corner the lofted copies round it over, except a taper alone, which is swept run by run with mitred corners.
2. **helix: `construction` of a growing helix without one.**
   - Fragment: old helix (1095-1098) says "in files written before the field … a growing helix without one is FreeCAD's". As history wording this reads as if only old files were meant.
   - The code: `core/model/src/file/v2.rs:2677` settles every growing helix without a construction read from a design file as `Freecad`, whatever the file's age. `core/model/src/document.rs:1005` gives a command's helix the edited helix's construction, else MitCad's. `core/model/src/features/helix.rs:212-219` (`settle_construction`).
   - Written: "a growing helix without one in a design file reads as `"freecad"`".
3. **sweep/pipe: the near-pass refusal's scope.**
   - Fragment: old "The near pass along a part of the path, and a Sweep's profile" (2299-2347) describes the sweep check as for any path ("is refused the same way when every copy of its profile holds a circle").
   - The code: `core/model/src/features/sweep.rs:1063` returns early unless some path piece comes from a 3D Equation Curve. `pipe.rs:616` (`path::equation_sources`) does the same.
   - Written: the check applies to path pieces made from a 3D Equation Curve.
4. **Minor, no conflict.** The old text says a surface sweep of curves takes "not … an end scale". The model does not refuse an end scale there (`sweep.rs:676-687` refuses twist, taper, rail and guide surfaces only), and `geometry/src/surface_sweeps.cpp` does not read the spec's scale. Written: "an end scale does not apply to the curves".

### Part B

1. **loft (surface, curve sections): rails.** "Surface extrude, revolve,
   sweep and loft" (old 3400-3403) says a loft's curve sections take "no
   centre line or rails"; "Surface Loft of curves through rails" (2080-2091)
   and "Surface Loft rails along open sections" (2450-2489) say rails are
   taken. Code: `core/model/src/features/loft.rs:653-657` refuses only a
   centre line for curve sections (`a loft of curve sections has no center
   line`); rails go to the kernel, which takes them for closed and open
   chains (`geometry/src/loft_skin.cpp`, `skinned_loft`, `meet_rails`).
   Written: rails taken, no centre line.
2. **loft (surface, curve sections): points.** Old 3400-3402 "every section
   a chain of one sketch's curves"; old 2777-2791 a point first or last.
   Code: loft.rs:643-652 allows curve sections and points; points only
   first or last (loft.rs:680-687). Written: points first or last.
3. **Surface extrude: refusal text of `curves` without `surface`.** Old
   3418: `only a surface extrusion sweeps sketch curves`. Code:
   `core/model/src/features/surface_sweeps.rs:47-49` `only a surface
   {what} sweeps sketch curves; a solid one takes profiles`. Written: the
   code's text.
4. **loft (hollow): unsupported message wording.** Old 2200-2201
   `… a hollow loft that is closed, along a center line or through rails`.
   Code: `geometry/src/loft.cpp:308` "centre line". Written: the code's
   text.
5. **loft `closed`: number of sections.** Old 365-366 "three or more
   sections" for every closed loft. Code: loft.rs:773-775 (and
   geometry/src/loft.cpp:379) refuse fewer than three only for a smooth
   closed loft (`a smooth closed loft needs three or more sections`); a
   ruled closed loft of two sections passes the model's check. Written: a
   smooth closed loft needs three or more.
6. **loft errors: where `tangent` fits.** Old error list 674-676 "`tangent`
   and `smooth` at a face"; old 394-399 and 2958-2974 `tangent` at a chain
   of edges too. Code: `EndCondition::fits`, loft.rs:304-309 (Tangent: Face
   or Edges; Smooth: Face only). Written: tangent at a face or a chain of
   edges, smooth at a face.
7. **loft perpendicular at 3D sketch curves: message.** Old 503-505 `the
   start condition perpendicular needs the face that the 3D sketch's curves
   lie on`. Code loft.rs:517-518 adds `: give it as the condition's face`.
   Written: the full text. Also added from code (no old fragment): the
   direction-at-curves-not-in-a-plane message (loft.rs:513) and the curve
   feature's perpendicular message (loft.rs:503).
8. **Surface extrude `curves`: of the profiles' sketch.** Old 3388 "sketch
   curves (of the profiles' sketch …)"; old 2039 "Profiles of a sketch may
   stand beside [a curve feature's curve]". Code: surface_sweeps.rs:71-73
   (sketch curves must be of the profiles' sketch) and 78-81 (a curve
   feature's curve beside profiles of any sketch). Written: both rules,
   each in its place.
9. **"a surface extrusion cuts nothing".** Not in the old text; code
   extrude.rs:1028-1029 refuses a surface extrusion's `cut_scope`. Added
   as such (a join/cut/intersect operation is the separate `a surface …
   is a new body or a new component`, surface_sweeps.rs:53-55).

### Part C

1. **emboss, a projected taper whose top collapses.** Old 1527-1528 says it "fails
   as before" (no wording); old 2881-2886 gives the general-face taper's own refusal
   (`the taper closes part of the profiles before their top: …`). These are two
   different routes, not a contradiction of fact, but "as before" had no current
   wording. The code: the projection route throws `the taper collapses the profile:
   its top has other edges than its foot` and `the tapered top of the profile could
   not be built` / `a tapered wall of the profile could not be built`
   (geometry/src/emboss_projection.cpp:726, 765, 781, 795); the developed (sketch on
   a general face) route has the "closes part of the profiles" refusal. Written so.
2. **emboss, `face`/`projection` with a sketch on a curved face.** sketch-geometry.md
   ("a `face`, `projection` or `direction` of its own is refused") vs the emboss
   section (any face with `projection` is projected). The code refuses a face,
   projection or direction for a developed sketch first
   (core/model/src/features/emboss.rs:318-324: `a sketch on a curved face is embossed
   on that face: no face, projection or direction of its own`). Written as the rule
   of `#### Emboss on a sketch on a curved face`.
3. **knurl `offset` without `length`.** The old text says "without `length` the whole
   face" and is silent on `offset`; the code refuses an `offset` then
   (core/model/src/features/knurl.rs:205-207, `a knurl over the whole face has no
   offset`). Written so.
4. **form.create `plane` segments default.** The old table gives no default; the
   code defaults it to 1 each (core/model-api/src/form.rs:96-98). Written so.
5. **form.create primitives.** The old table lists box, cylinder, sphere, plane,
   face, cage; the old "Forms from imported cages" section and the code also have
   `kept_cage` (core/model-api/src/form.rs, `PrimitiveInput`; schema
   core/mcp/src/schemas/form.rs:112-114). Added to the row.

### Part D

1. **boundary_surface guides: what a guide may be.** "Guide curves of a loop" (old 4120-4122) refuses "a guide that is not sketch curves"; "Fill a Loop through curve features" (old 1727-1743) and the guides bullet of `boundary_surface` (old 3706-3708) take a curve feature's curve as a guide. Code: `core/model/src/features/boundary_surface.rs:344-350` refuses only a guide with `body` or `point` ("a guide curve of a boundary loop is sketch curves or a curve feature's curve"); `read_guide` (`boundary_surface.rs:740-746`) reads a feature guide. Written: sketch curves or a curve feature's curve; edges and points are refused with that message.
2. **`chain` on a guide and on a patch's `sketch_curves`.** "Guide curves of a loop" (old 4106-4107: "A guide has no continuity and no `chain`") and patch (old 3223-3224: "not `chain` or `reversed`") exclude `chain`. Code: neither check refuses it (`boundary_surface.rs:339-381`; `patch.rs:152-164` refuses only `reversed`), and both read the curves through `SketchCurves::curves` (`boundary_surface.rs:747-750`, `patch.rs:291-293`), which adds the curves `chain` joins (`core/model/src/features/path.rs:250-262`). Written: `chain` adds the curves joined to them. (The application may never send it; unsure whether this is intended, see (d).)
3. **extend_surface distance sign.** The `extend_surface` entry (old 3502) says "`distance` (more than 0, …; a negative one sets the boundary back …)"; "Extend: a setback and To Object" (old 2378, 2396) takes negative distances and refuses 0. Code: `extend_surface.rs:110-127` refuses only 0 or a non-finite value (`the extension must not be zero (a negative one sets the boundary back), got …`); `evaluate` (`extend_surface.rs:150-165`) passes negative distances to the kernel. Written: any distance but 0; negative is a setback.
4. **extend_surface default extent.** Old 2427-2428: "the default extent is a distance". Code: `distance` is `Option`, default none (`extend_surface.rs:49`), and a definition with neither `distance` nor `to` is refused (`extend_surface.rs:100`, `163`). Written: one of the two is needed; the "default" sentence dropped.
5. **patch "sketch_curves without edges or openings" message.** Old 3257 gives `no edges or opening to fill selected` for that case; the code gives it whenever the loop has none of `edges`, `openings`, `opening` (`patch.rs:142`), sketch curves or not. Written as the code does.
6. **boundary point refusals.** Old 3726-3727 "a point in a loop or among crossing curves" and 3712 "the first or the last of `u` may be a point". Code `boundary_surface.rs:402`, `466-473`: a point one way must be first or last and only without crossing curves; crossing curves cannot be points. Written with the three messages.

## Fork A: sweep, pipe, coil, helix, rib/web

Old line numbers are of `core/model-api/src/reference/sweeps-surfaces.md` at
the branch's rebuild commit (topic files rebuilt from dev). "→" names the
new place (`###` entry / `####` subsection). Every ticket number
(`mitcad#N`, GitHub and Cloud report numbers) is dropped everywhere and not
listed again below.

### `### sweep` (old 7-183)

- JSON examples (4 blocks) → `### sweep`, unchanged.
- Surface sweep pointer (26-27) → `### sweep` intro + `#### Surface sweeps`.
- Shared code paths, unitless fractions, examples `tools/cli/tests/f3_*.json` (29-33) → `### sweep` intro.
- `profiles` regions, touching regions, holes (35-36) → `profiles` bullet.
- Start crossing: nearest the regions, first of crossings within a micrometre, else nearest middle of bounds, profile beside path swept as placed (36-41) → "Where the sweep starts" bullet.
- `path` is a path; fixed helix keeps angle to axis (Sweep6 test); helix/coil keep section in plane through axis (42-46) → `path` bullet.
- Mitre at corners; closed-edge profile swept as two halves (ellipse seam example); positive volume, mitre sides folding may pass shape check (47-52) → `#### Sweep corners and varied sweeps`, first bullet.
- `orientation` perpendicular/parallel with fusing of turned-back copies (53-57) → `orientation` bullet.
- `twist_angle` (58-59) → `twist_angle` bullet (+ "must be a number" from code).
- `taper_angle` sign, `s tan(taper)`, cone/square, 5° over 50 mm → 18.75 mm (59-64) → `taper_angle` bullet.
- Closing taper as extrusion taper with topology events, line / smooth curved path bent, caps planes, walls B-splines 1e-7, curve-by-curve with `#k`, not where profile reaches centres of curvature (65-74) → `#### Sweep corners and varied sweeps`, third bullet.
- Closing-taper refusal message (74-77) → `#### Sweep Taper Angle` (refusal list).
- `guide_rail`, `profile_scaling` scale/stretch/none, `rail_point`, twist & taper ignored (78-82) → `guide_rail` bullet.
- `rail_point` plane: crossings in order, 1e-3 mm / millionth tolerance, failure message, `fraction`, where they agree/differ, tests, imports and command take `plane` (83-103) → `rail_point` bullet with sub-bullets.
- `guide_rail2`: movement, turn, sizing scale/stretch/none, each rail own rail_point, tests, rails meeting is an error (104-113) → `guide_rail2` bullet (+ exact messages from code).
- `end_scale` 0.01-100, proportional, cone frustum, reached at each end with extent, with twist & taper, refused with rail/guide surfaces/fixed binormal (114-119) → `end_scale` bullet (+ messages from code).
- `guide_surfaces`: form, split face pieces, frame, thread example, on faces within 1e-4 mm vs beside (nearest points), perpendicular only, twist/taper ignored, usually an edge or sketch curves, passing over itself in pieces fused, helix link (120-135) → `guide_surfaces` bullet (+ code messages: selected twice, not both, perpendicular).
- `body_links` form, OccurrenceLink, read and moved, refusal, failure message (136-145) → `body_links` bullet (+ exact refusal text from code).
- `extent` full/partial, fraction/fraction2, `.f3d` names, left-out fraction2, closed path f1+f2<=1, panel Distance 1/2, 1/1 written as full (146-152) → `extent` bullet.
- Preview `sweep_path` closed/profile_at start/end/inside, reported when failing, not for face/fixed curves/curve-only surface sweep, test (153-161) → last bullet of `### sweep` (merged with `start_tip`/`end_tip` from 2650-2652).
- `flip` (162-163) → `flip` bullet.
- Varied sweeps: smooth loft; path smooth, perpendicular, not round a closed path, `unsupported: …` (165-168) → `#### Sweep corners and varied sweeps`, second bullet, rewritten from the code (contradiction 1 in the notes).
- Plain sweep mitre; unbuildable mitre rounded or profile turns through (168-171) → `#### Sweep corners and varied sweeps`, first bullet.
- Profile within 1e-7 mm of an end; fraction 0 + whole fraction2; extent covering none is an error (171-173) → `extent` bullet.
- Faces (175-182) → `#### Sweep faces`, unchanged.

### `#### A fixed binormal` (old 184-200)

All facts → `#### A fixed binormal` (frame definition, level profile on sloped path, `.rvt` rail pieces, refusals, failure along binormal or at a corner, geometry method, test). Added from code: the exact refusal texts and `unsupported: a fixed binormal along a path with corners`, the zero-length message.

### `#### A Frenet or auxiliary frame` (old 202-240)

All facts → `#### A Frenet or auxiliary frame` (three frame types with every detail, OCCT modes 1e-7 mm, code files, test `test_sweep_frames` with its quarter-turn check, patch 1030, refusals, FreeCAD import modes). Added from code: "one frame at a time" message and the refusal texts.

- Dropped: "which bent the pipe between its sections" (240-235, the patch's fixed bug, history; the patch number and what it corrects stay).

### `#### A body face as the profile` (old 242-256)

All facts → `#### A body face as the profile`. Refusal list split by the code's three messages (same set of refused inputs).

### `#### A profile that passes through itself` (old 258-282)

All facts → `#### A profile that passes through itself`.
- Reworded history: "it is swept as before" → "it is swept in one piece".

### `#### Fixed curves of a surface sweep` (old 284-295)

All facts → `#### Fixed curves of a surface sweep` (+ the code's message texts).

### `### pipe` (old 749-981)

- JSON example → `### pipe`.
- `section` kinds, `size` meaning, `.f3d` variant volumes, orientation of square/triangle (757-763) → `section` bullet.
- Closed path in no plane: axis of vector area, level normal axis × tangent, fixed-binormal sweep, closes on itself hollow or not, 11.5°/sine 0.2 limit, figure-eight fallback to corrected Frenet frame, circle closes along any frame, tight-bend warning uses half-diagonal, 3 mm square built and warned (763-783) → "Round a whole closed path in no plane" bullet.
- Tests `sketch3d_pipe.json`, `cli.pipe_closed_square_reported` (783-794) → same bullet, names kept; the detailed list of what each test checks is dropped as test detail (the files are named; the behaviour they pin is stated above it).
- `thickness` (795-797) → `thickness` bullet.
- `extent` (798-799) → `extent` bullet.
- `corners` (800-813): mitered/rounded, geometry of each, fallback order kink → other kind → turned section, one kind for every corner, tests → `corners` bullet.
  - Dropped: "A design saved before the choice reads as mitered, as it was built" (history; the rule "left out: mitered" stays).
- Tight bends (814-842) → `#### Pipe tight bends`, all facts and messages.
- Passing through itself (843-946) → `#### Pipes that pass through themselves`, split into bullets: where it cuts, the pieces, the information note, where frames are known (plane, lone helix, lines+arcs in no plane, circular any path), curved piece between mitres, planar tight bend of ellipse/spline built from boundary (all conditions, bore radius rule, no boolean, centre surface inside), helix bend in no plane (slot, crease tracing, face splits), not built in pieces (curves, >179° corner, the reasons), refusal messages and places, union sanity rule, corner pieces when one piece fails, `MITCAD_TRACE_PIPE_FOLDS`.
  - Dropped: "88 of 89 s along four turns of a helix" (a timing measurement behind the skip rule; the rule stays).
  - Test list condensed: `geometry.pipe_folds` with its kinds of check (valid, no crossing faces, volume against the union of primitives or the sampled reach volume, as pipe and as sweep, the turning-back refusal); the per-case list (three-quarter arc, chamfer, crossing path, polyline in no plane, ellipse/spline radius 2, helix radius 3 with three seams, tolerances 1e-6/1e-5/3e-7) dropped as test detail.
- Turns that overlap (947-972) → `#### A pipe along a helix whose turns overlap`, all rules, the message, the distance rule (`5 cos α`), places, extent scope, square/triangle corners not refused, tests (detail of the mock test cases dropped).
  - Dropped: "joined in pieces as above, they took minutes" (history; the shape described stays).
  - `MITCAD_TRACE_PIPE_FOLDS` (970-972) → `#### Pipes that pass through themselves`.
- Preview `sweep_path` with `corners` (973-977) → last bullet before faces.
- Faces (979-981) → `### pipe` Faces paragraph.

### `### coil` (old 983-1037)

All facts → `### coil` (plane/center/axis/handedness, helix kinds, angle, section kinds and position, screw motion and volume, `start`/`end` with every rule, panel leaves zero ends out, failures, faces, exact cylinders, `#k` pieces, merge after cut/join).
- Dropped: "a coil without ends is built as before" (history).

### `### helix` (old 1039-1161)

- Intro paragraph (1047-1060) → `### helix` intro; surface pointer → `#### Surface helices`.
- `growth`, `construction` three kinds (1062-1093) → `#### Helix growth and its construction`, all facts.
- Stored construction rule (1095-1099) → same subsection, rewritten from the code (contradiction 2 in the notes): "in files written before the field" → "a growing helix without one in a design file reads as `freecad`".
- `start`/`end` (1101-1111) → `#### Helix flat ends` (+ the code's refusal text).
- `piece_shift` (1113-1123) → `#### Helix pieces and their seams`. Dropped: "as before" (history).
- Thread as one B-rep (1125-1136) → `#### Threads as one B-rep`. The bug note "the sweep in pieces left a thread running out past the end face of a body in many small faces, some of them slivers, that a later union … could not take" is turned into the standing rule "a thread running out past the end face of a body so stays a few whole faces, which a later union … takes"; the patches 0591-0593 and their timings stay.
- Crest core, cut away, split every third of a turn, merge, failure (1138-1151) → `#### Threads as one B-rep`.
- Other helices on a cylinder (1153-1158) → `#### Threads as one B-rep`, last paragraph.
- Faces (1160-1161) → `### helix` Faces.

### `### rib, web` (old 1163-1368)

- JSON examples → `### rib, web`.
- Rib growth and thickness (1175-1178) → first bullet.
- Web growth, every curve kind, rings, spline corners, too-thick and point refusals (1179-1194) → second bullet.
- Web joins: mitre, sharp-angle cut, run keeps side, Y/T hull, T stem square (1194-1206) → third bullet.
- `extent` (1207-1211) → `extent` bullet.
- `curves` from an Intersection Curve (1212-1219) → `curves` bullet.
- `extend_ends` (1220-1257) → `#### Rib and web ends` (bullets: who takes it, cut back past a wall, continuation, partial close-off with face kinds and sharp-rim rule, no-face warning texts, end in material).
  - Dropped: "so ribs and webs saved before it keep their ends as drawn" (history; "absent: false, ends as drawn" stays).
- `end_offset` (1249-1251 and 1258-1262) → `#### Rib and web ends`, last bullet (both fragments merged).
- `direction` (1263-1272) → `#### Rib direction`. Dropped: "as before" (history).
- Normal to Curves (1273-1303) → `#### Rib Normal to Curves`, all facts and messages.
- `draft_angle` (1304-1339) → `#### Rib and web draft`. Dropped: "as ribs and webs saved before it" (history). "as `end` was" → "as `end` is undrafted".
- Faces (1341-1350) → `#### Rib and web faces`.
- Patterns (1352-1357) → `#### Ribs and webs in patterns and as one region`.
- One region (1359-1368) → same. Dropped: "as before" (history).

### `## Sweep Taper Angle along corners and its refusals` (old 1966-2004)

All facts → `#### Sweep Taper Angle`: corner threshold 1e-4 rad, run by run, offset carried, copy turns, mitre, face names, no names where runs meet, sweep each way and fuse, the three refusal kinds with their texts, closed-path refusal, `KernelError` listing, code, tests. "the caps `start` and `end` as before" → "the caps `start` and `end`". "Round a whole closed path a taper stays refused as before" → "round a whole closed path (as every varied sweep)".

### `## Perpendicular sweeps along paths that run straight at a point` (old 2229-2260)

All rules → `#### Frames along paths that run straight at a point` (scope incl. pipe, kinds of path, carried frames, exact size, surface sweeps alike, other paths keep their frames, code, tests).
- Dropped: "the corrected Frenet frame the sweep followed jumped beside that point: the sweep failed with "the profile could not be swept along the path" at `end_scale` 1 while 0.99 built" (fixed bug, no standing rule beyond the one stated).
- "named as before", "are as they were", "still fails in words as before" → present tense.

### `## The near pass along a part of the path, and a Sweep's profile` (old 2299-2364)

- Intro (2301-2304) → `#### A pipe's near pass` (rule) with the link to the 3D Equation Curve section.
- Part of a Pipe's path (2306-2316) → `#### A pipe's near pass`.
- Sweep (2317-2336) → `#### A sweep's profile around a near pass`.
- Not checked (2337-2347) → same subsection, "Not checked" paragraph.
- Code (2349-2353) → split between the two subsections.
- Tests: the unit test names and the test file → `#### A pipe's near pass`; the per-case list of the figure-eight test (2357-2363) dropped as test detail; "no kernel call for a refusal" kept in the sweep subsection.
- App link → `#### A sweep's profile around a near pass`.
- Added from code (`pipe.rs`/`sweep.rs` `refuse_near_pass`): the check applies to path pieces made from a 3D Equation Curve only (the old fragment said so only by "Follows the Pipe's near pass of a 3D Equation Curve"), and the pipe's message text.

### `## Points as a sweep's profiles` (old 2593-2675)

All facts → `#### Points as a sweep's profiles` (example, field table, every rule and message, what it builds, faces, preview tips, the loft through point-profile-point, code). Tests: names kept, the per-test contents dropped as test detail. Dropped: "nothing in it changed" (about the loft; history wording; the rule that it builds one solid with a tip at each point stays).

### `## Guided sweeps along a helix` (old 4321-4370)

- Screw-motion rule, tolerances 1e-4 mm and 1e-3 rad, pieces of a third of a turn, fixed binormal axis, exact cylinders, fuzzy 1e-5 mm, faces of one surface stay apart → `#### Guided sweeps along a helix`.
- Crossing choice (4346-4349) → same subsection and the `profiles` start bullet of `### sweep`.
- Code and tests → same subsection.
- Dropped as history / fixed bug: "fused exactly, a cap's wire came out crossing itself for some inputs a micrometre apart" (the reason for the fuzzy value; the value stays); "merged, the turns' sides … became one face" turned into the rule "so that the turns' sides on one cylinder do not become one face"; "Swept along the path's own curves … took over three minutes to fuse, into an invalid solid; now about 5 s"; "Before, the crossing nearest to the middle of the profile's bounds was taken … a pitch away from where the `.f3d` file's sweep lies"; the whole `.f3d` import case paragraph (4355-4363: the nut's thread, its fallback, the volumes 15 485.06 / 15 485.1 / 15 493.80 mm³ and 8.3 µm) — history of one import; the standing fact "the result is the union of the turns exactly" stays.

### Other topics' fragments judged

| Fragment | Judgement | Where |
|---|---|---|
| import-export "Mesh bodies in surface operations" (lists sweep/pipe/coil/helix/rib/web participants) | a mention: the rule is about mesh bodies; stays there | each entry links to it |
| import-export ".solidcraft import" (frame members as `pipe`/`sweep`) | mention (what the import writes) | stays |
| sheet-metal "Contour Roll" (`sweep` is an arc's sweep angle key) | mention, not the feature | stays |
| sketch-projections "Portions of sketch curves and profiles assembled across sketches" (`profile_curves` of extrude, revolve, sweep, loft) | shared field of four features; stays there | `profiles` bullet links to it; `#### Surface sweeps` repeats the surface rule briefly |
| construction-measure "Measure's live readout…" (`sweep` of a circle) | mention, not the feature | stays |
| construction-measure "Curvature comb…" (a helix curve) | mention | stays |
| solid-features "Profile offsets of small circles…" (a tapered sweep runs as an operation) | mention (crash handling of the offset) | stays |
| sketch-3d "Pipe and Sweep along 3D sketch curves" | describes the typed path form for many consumers (paths, rails, loft, patterns, planes); stays | `### sweep` `path` and `### pipe` link to it; the surface-sweep conversion refusal (1834) repeated in `#### Surface sweeps` |
| sketch-3d "Curve tools: Helix Curve, …, Surface Helix", the **Surface Helix** part (2469-2506) | DESCRIBES the `helix` feature's `surface` mode | moved → `#### Surface helices` (all facts: walls and curves, helicoid, `Kernel::helix_sheet` 1e-6 mm, new body, MitCad's construction refusal and text, no curves on a solid helix, ratio heights, growth, flat ends, `detail::screwed_wire`, narrowing failure, both examples). The tests paragraph (2508-2523) stays in sketch-3d (it covers the helix curve too); the helix entry names the three test files. |
| sketch-3d "A 3D Equation Curve through a Move or a projection, and a Pipe wider than its near pass" (not in owners.tsv for pipe) | describes the curve's checks for every consumer; stays | `#### A pipe's near pass` links to it |
| assemblies "End ports" / "The kernel" | mentions (end ports of a pipe; flex built by `pipe`) | stay |
| holes-machine-elements "Gear Pair" (`helix` teeth) | mention | stays |

## Completeness check, fork B (loft; Surface modelling, free edges, chains of edges)

Old line numbers are of `core/model-api/src/reference/sweeps-surfaces.md` at
the branch's rebuild commit. New places: `### loft` and its `####`
subsections; `## Surface modelling` and its subsections.

### `### loft` (297-699)

- JSON example (299-308) → `### loft`, first example, unchanged.
- `sections` kinds, points only first or last, kernel matches edge counts
  (310-313) → Loft sections. Added from code: `profile_curves`,
  `feature_curve`, `link`, the refusals `it is listed more than once`, `a
  point can only be…`, `a closed loft has no point sections`, `a loft needs a
  section that is not a point` (loft.rs:678-735).
- A face with holes lofts its outer boundary, tangent/smooth follow faces
  next to it, the body keeps its face (313-316) → Loft sections, last
  paragraph.
- Two rings make a hollow loft; holes that cannot are left out with a
  warning (316-321) → Hollow lofts and holes left out.
- `ruled`, two sections straight, three circles parabola (322-324) → Smooth,
  ruled and closed lofts.
- Hermite surface, reference volumes 9503.318 / 12880.53, chord lengths,
  parabola at the ends, corner-for-corner matching (324-336) → same.
- Whole circle/ellipse in `Convert_RationalC1`, C1 and periodic (336-341) →
  same; "so Offset Face works on it" kept as the consequence.
  Dropped: "Before, the default form's arcs met at knots twice over, the
  side was a crease … and Offset Face on it failed" (341-343): history.
- Two sections eased faces, B-spline, 1e-7 mm, ruled same as smooth, tests
  (344-364) → same bullet. Kept: "as the `.solidcraft` import makes every
  loft". Dropped: "(mitcad#2141, mitcad#2143; ruled ones too since
  mitcad#2191 …)" ticket numbers/history; "Without it the faces met at a
  crease … faces only tangent on surfaces of their own were offset into
  edges of an invalid range" (355-359): history of the fixed bug; the
  standing rule (a Shell or Thicken can offset them) kept. "as before"
  (360, 362) dropped as history wording.
- `closed` (365-368) → Smooth, ruled and closed lofts; corrected by code:
  three or more sections only for a smooth closed loft (see notes,
  contradiction 5); added the refusal texts from loft.rs:767-774.
- `surface` sheet body, no caps, `isSolid` false, new body or component
  (369-371) → Surface lofts.
- Curve sections loft a surface only, end conditions, no centerline, rails
  (372-382) → Surface lofts (curve sections, "How a loft of curve sections
  is built"). Dropped: "Since mitcad#2345 … since mitcad#3051" history.
- `edges` section: named edges, any order, need not be whole boundary,
  examples (three of a box's top edges…), faces `side(<edge name>)`, mixes
  with sketch curves (382-389) → Surface lofts, `edges` bullet.
- `perpendicular` at edges: face they all bound, else `face`; message
  (389-394) → Loft end conditions, `perpendicular` bullet.
- `tangent` at edges, refusal text (394-399) → Loft end conditions,
  `tangent` bullet.
- `direction` and `smooth` do not fit, message (400-401) → Loft end
  conditions "Which condition fits"; and Surface lofts `edges` bullet.
- Free edges `openings`, example, `Kernel::opening_curves`, `side(<face>)`
  `#k`, perpendicular default face, refusals, panel picks (402-418) →
  Surface lofts, `edges` bullet (example moved to the 4th JSON example of
  the entry).
- `centerline` (419-420) → Centre line, frame and orientation.
- `frame` with forms, 1e-7 mm, FreeCAD Frenet/Auxiliary/Binormal (421-427)
  → same; link to the old sweep subsection anchor replaced by `#sweep`.
- `orientation` (428-433) → same; added the refusal texts (loft.rs:804-813).
- `tangent_edges` all facts: tolerance 1e-6 rad, merge/keep, MCP default,
  joined edge within 1e-8 mm, cross tangent formula, closed edges' start
  rule, corners, applies to every form, tests (434-464) → Tangent edges.
  Dropped: "as a design saved before the choice built" (439): history.
  "former join(s)" reworded "join(s)".
- `start_condition`/`end_condition` intro, derivative definition, reference
  models `loft_*` in `MITCAD_F3D_MODELS` (465-472) → Loft end conditions.
- `direction` (473-483) → same; added code's message for curves out of a
  plane (loft.rs check_end_section).
- `tangent`, `smooth` (484-488) → same.
- `point_tangent` (489-492) → same.
- `perpendicular` all facts incl. 0.01 mm, message, knot halving, test list
  (493-519) → same; ticket numbers dropped; 3D-sketch message completed by
  code (": give it as the condition's face").
- perpendicular with rails, 5e-7 rad, refusal text (519-532) → End
  conditions with rails, first bullet.
- tangent with rails easing formula, test (533-543) → End conditions with
  rails, second bullet. Dropped: "Before, the loft left the section at the
  rail's own angle and the tangency was lost" (544-545): history.
- Corners' takeoff planes, weights >0 ≤10, slots (547-550) → Loft end
  conditions (weights in its intro with the code's message, corners in
  their own paragraph).
- Free-end rule `2 c - (c·d) d`, weight formula, `r / 2`, reference models,
  cubic/quintic (552-569) → same, unchanged.
- `fit: quarters` paragraph all numbers (571-594) → same, unchanged.
- `rails` (595-657): meet within 1e-4 mm/1e-6, in order, ignored beyond,
  split edges → Loft rails first bullet; stretching rule and formula →
  Stretching; outermost line, Bezier blend, C1 → Between sections; result
  independent of vertices, closed edge seam at a rail, corresponding points
  rule, arc-length cut, mirrored → Matching; two rails one map, three or
  more each part, single rail, end conditions → Stretching; 0.24 % volume of
  `loft_rails_circle_two` → Stretching (present tense, "than the stored
  body"). Dropped: "Until mitcad#2533 the sections were interpolated by one
  curve … (0.108 mm between the rectangles of GitHub …#607's design)" and
  "Lofts along rails through two sections are as before" (621-627):
  history. "Until mitcad#2374 the bends were shared out by the smooth step
  … (by up to 2.69 mm on that design)" (635-639): history; the standing
  consequence (a straight run does not stand out beyond the rail) kept.
  "now give 0.24 % more volume than that rule and" → "than the stored body".
- Own interpolation with end conditions or rails vs through-sections;
  importer 0.5 % / 0.1 %, quarters, kept when edited, rail+condition
  stored surface, one-rail 10 % case falls back (658-673) → Lofts in
  imports. Ticket numbers dropped.
- Errors (674-684) → Loft errors (summary) with each message at its place;
  corrected for `tangent` at a chain of edges (contradiction 6) and the
  code's unsupported texts.
- Faces (686-698) → Loft faces. "under `keep` the names are as they were" →
  "under `keep` every edge names its own face" (history wording).

### `#### Rails of chains, and where a rail cannot be followed` (700-747)

- Piecewise fit, breaks (sections, joints, knots), own derivatives, join
  rule 1e-8, crease above 1e-6 rad → Loft rails, "The bends piece by
  piece". Dropped: "(a cubic across one converged so slowly that a fitted
  spline rail could fail too)", "(a mean of the two pieces' at a break was
  off where they differ)", "Fitted in one piece, the bend missed the rail
  … (GitHub #610), failed with …" (709-720): history of the fixed bug.
- Errors naming rail and place, 1e-7 / 1e-5 mm, wording variants, detail
  → "Where a rail cannot be followed".
- Tests (731-741) → Loft rails, Tests. GitHub numbers replaced by "reported
  designs". Dropped: "They place points … a construction point along a
  path then took only a sketch's lines and arcs (`sketch_chain` and
  `path_curve` …), not its splines; it runs along them since mitcad#3981"
  (743-747): history; the fact that the tests place fixed construction
  points from a DXF export kept.

### Surface extrusions, revolutions and lofts of curve features (2006-2079)

- GitHub #1670 intro "could be a path, but not …. Now …" (2008-2014):
  history; the current rule kept in Surface modelling > Curves of a curve
  feature intro.
- Examples: extrude and revolve → Curves of a curve feature; loft
  `feature_curve` → `### loft` third example.
- Reference re-read on recompute, `c1`… names (2027-2032) → Curves of a
  curve feature.
- Extrusion direction only, revolution about axis, project_axis refusal,
  profiles beside, sketch curves not (2033-2040) → same ("as before"
  dropped; project_axis message completed from revolve.rs:271).
- Loft `feature_curve` section facts (2041-2045) → Surface lofts,
  `feature_curve` bullet.
- Refusals with messages (2046-2058) → Curves of a curve feature (and the
  two loft-relevant ones in Surface lofts).
- "Unchanged: sketch curves and profiles … saved designs, whose `curves`
  read as before" (2059-2062): history, dropped.
- Code and tests (2064-2078) → Curves of a curve feature, Code/Tests.

### Surface Loft of curves through rails (2080-2120)

- Curve sections take rails, each meets every section, closed chains split
  and lofted by the kernel's `loft` (2082-2086) → Loft rails, last bullet.
- "Open chains with rails were refused (… taken since mitcad#3822)"
  (2086-2088): history; current rule (taken) in Loft rails, open sections.
- `closed`/`ruled` refused with rails; centre line refused, message
  (2088-2090) → Loft rails intro, Surface lofts.
- "The Surface Loft panel no longer refuses rails" (2090-2091): history,
  dropped (an app fact).
- Merge pairing by the way between centres, cosine 0.1, side-by-side
  compare normals (2093-2103) → Tangent edges, "Which way round". Dropped:
  "Before, only the two normals' own directions were compared …" (2098-2102)
  history.
- Code, tests (2105-2119) → `### loft` intro (code) and Tangent edges /
  Loft rails tests.

### Surface Loft of closed sections at an angle, Keep (2121-2156)

- Matching rule (2123-2134) → Surface lofts, "Closed sections that lie on
  planes…". "as before" dropped.
- "Before, OCCT's matching compared … rounding chose" (2136-2140): history,
  dropped.
- Code `align_closed_sections`, `loft_sheet` → `### loft` intro. Tests →
  Tangent edges tests (perpendicular circles, Keep) and Surface lofts tests
  (`cli.surface_loft_circles_reported`, report design described without
  sketch names "Sketch4's c1 and Sketch2's c5" → "two sketches' circles on
  perpendicular planes").

### A hollow loft through two rings (2157-2228)

- All facts → Hollow lofts and holes left out. Message corrected to the
  code's "centre line" (contradiction 4). Dropped: "(mitcad#5245)",
  "(mitcad#1183)", "Single-loop profiles and faces of bodies loft as
  before" (2210): history.

### Surface extrusions of curves as drawn (2262-2282)

- All facts → Surface modelling > Curves as drawn. Dropped: "Off, as
  before" → "Off"; "Before, a spline bending to the right … came in with its
  faces turned over" (2275-2277): history; the reason (the signed volume of
  the reference comparison) kept.

### Surface Loft rails along open sections (2450-2509)

- GitHub #1321 lug story "was refused … It now builds" (2452-2457):
  history; the case survives as the test description.
- Vertices at the ends, tolerance (2463-2467) → Loft rails, open sections.
- Turned by the rails, refusal text (2468-2476) → same. Dropped: "On the
  reported lugs the two ways round differed by 0.03 mm in all and the
  nearer one crossed the rails" (2469-2471): history of the case.
- Stretched between rails, beyond outermost, one rail, end conditions
  (2477-2482) → same.
- Words: surface `rail 2 misses the second section by 0.5 mm`, solid
  profile (2483-2485) → Loft rails, Refused bullet.
- "The model's loft passed rails … only the kernel refused them" (2487-2488):
  history, dropped. `closed`/`ruled` refused, point unsupported (2488-2489) →
  Loft rails intro.
- Panel offers Free and Perpendicular, Tangent too; it offered Point Sharp
  … (2491-2495): app history; the model rule (`the start condition
  point_tangent does not fit a curve section`) kept in Loft end conditions.
  App reference "Surface Loft and Blend Surface between two lugs" dropped
  (app/COMMANDS.md describes the app).
- Code, tests → Loft rails tests (`geometry.loft_open_rails`,
  `core.lug_bridges.loft`), Loft end conditions test list
  (`geometry.loft_perpendicular` open half circles; "they were refused
  before" dropped).

### Surface Loft to a point …; sketches on general cones and cylinders (2775-2850)

- Curve sections and a point: all facts → Surface lofts (`point` bullet and
  the refusal messages in Loft sections / Surface lofts); tests → Surface
  lofts tests.
- Sketches on general cones and cylinders: all facts → Surface modelling >
  Sketches on general cones and cylinders. Dropped: "as before" after the
  last refusal. The link to "Tapers, Emboss offsets and decals …" →
  `#emboss`. "Decals lie on them too (mitcad#4312)" → bullet "Decals lie on
  them too".

### Surface Loft's Reverse Edge Pairing and Tangent to Face (2924-2983)

- GitHub #1517 intro "came out twisted … took only free and perpendicular"
  (2926-2928): history, dropped.
- Why it twisted: OCCT `BRepFill_CompatibleWires` `SearchOrigin` rule,
  straight vs chords within 90°, hundredths of a mm (2930-2939) → Surface
  lofts, "Open sections without rails…". "The automatic pairing stays
  OCCT's; the loft can now be told …" → covered by the `reverse_pairing`
  bullet.
- `reverse_pairing` all facts and refusals (2941-2956) → Surface lofts,
  `reverse_pairing` bullet, with the code's texts for the closed and ruled
  refusals (loft.rs:668-675). Dropped: "A loft saved before has no field
  and builds as before" (2955-2956): history (default false, left out,
  kept).
- `tangent` at a chain of edges all facts (2958-2974) → Loft end conditions,
  `tangent` bullet; rails easing → End conditions with rails, `tangent`.
- Code, tests (2976-2982) → `### loft` intro, Surface lofts tests.

### Surface modelling intro (3348-3359)

- All facts → `## Surface modelling` intro. Link "Patch, Stitch and
  Thicken" → `#patch`, `#stitch`, `#thicken`.

### Surface extrude, revolve, sweep and loft (3361-3425)

- Intro, example, `profiles`, `curves`, both → same section; refusal texts
  from code (surface_sweeps.rs:48-72, extrude.rs:1026-1029).
- Loft `curves` sections bullet (3400-3417) → `### loft` > Surface lofts
  (all facts: `loft_sheet`, all open or all closed, ruled/smooth/closed,
  end conditions to `Kernel::loft` as `LoftSection::Chain`, faces names,
  `edges` and `openings`, `opening_curves`, surface loft of profiles and
  faces, 3D sketch curves/loops/rails). Corrected: "no centre line or
  rails" → rails taken (contradiction 1). Link "Pipe and Sweep along 3D
  sketch curves" → `sketch-3d.md`.
- Refused (3418-3421) → same section, with the code's texts.
- Imports (3423-3425) → same section.

### Free edges (3427-3450)

- All facts → `### Free edges`.

### Chains of edges (3636-3645)

- All facts → `### Chains of edges`, unchanged.

### Surface extrusions of 3D sketch curves out of the sketch plane (4285-4320)

- All facts → Surface modelling > Curves out of a 3D sketch's plane. "as
  before (\"Curves of 3D sketches that grow walls and surfaces\")" → link
  to sketch-3d.md with that name; "still fails" → "fails".

### Free edges as paths (4372-4409)

- All facts → Free edges > Free edges as paths. "written as before" →
  "written without `openings`".

### Surface extrusions of a 3D sketch's reference curves (4410-4459)

- All facts → Surface modelling > A 3D sketch's reference curves. Dropped:
  "before, a line was swept along the helix" (4441): history; "still
  refused" → "refused".

### Free edges as axes and along paths (4460-4510)

- "Follow-up of … (GitHub …#882)" (4462-4463): ticket reference, dropped.
- All other facts → Free edges > Free edges as axes and along paths.
  "beside every reference it took before" → "beside every other
  reference". Dropped: "Before mitcad#2889 such a path was refused there"
  (4495-4496): history.

### Other topics' fragments judged

- import-export.md, "Mesh bodies in surface operations": lists `loft`
  among the features that refuse mesh participants and a mesh face as a
  loft section. A rule about mesh bodies for many features: a mention, not
  a description of the loft. Left; the loft's Loft errors and the Surface
  modelling intro link to it.
- import-export.md:1241, the `LoftFeature` row of the `.f3d` mapping table:
  how the import maps the file's loft, with a link to `#loft`; a mention
  (the import's own description). Left. Its 0.5 % fact is the same as
  Lofts in imports.
- sketch-projections.md, "Portions of sketch curves and profiles assembled
  across sketches", lines 733-736: describes the loft's `profile_curves`
  section (one closed loop without holes, message). Moved into Loft
  sections; replacement link proposed in ss-notes-B.md. Lines 742-746
  (app panels send `profile_curves`): an app fact, left.

## Completeness check, fork C (emboss, knurl, wrap_body, boundary_fill, midsurface, form)

Old line numbers are of `core/model-api/src/reference/sweeps-surfaces.md` at the
branch's rebuild commit. "New" names the `###`/`####` section of the new topic file.

### `### emboss` (old 1370-1572)

- 1372-1376 first JSON example → New `### emboss`, first example (kept verbatim).
- 1378-1381 profiles of one sketch, set, glyphs; raised by depth (> 0), sink cut,
  code path → New intro + `depth` bullet (the `> 0` now with the code's message
  `the emboss depth must be greater than zero, got …`, emboss.rs:248-252).
  Dropped: "mitcad#458" (ticket number).
- 1383-1385 planar face → `#### Emboss on a planar face` (verbatim).
- 1386-1396 cylindrical face: wrapped_emboss, emboss.cpp, sketch plane parallel to
  axis, s/r map, lengths, grows radially, bore other way, sink reaching axis /
  wider than circumference / across axis fail → `#### Emboss wrapped onto a
  cylinder or a cone`, first bullet; added the code's messages (emboss.rs:585-602).
- 1397-1409 conical face: face_cone, development, hypot/atan2 formula, α, ρ0,
  normals growth, countersink, failures → same section, second bullet (+ code
  message for origin past apex, emboss.rs:636-640). Dropped "mitcad#473".
- 1410-1432 wrap offsets: fields, units/expressions, WrapOffsets, along_axis
  counting (+Z/+Y/+X, rod note), around right-handed, rotation about middle, rigid on
  cylinder / new height on cone, left out when absent / written when given 0 too,
  non-numbers fail, non-zero on unwrapped fail with message, one-turn warning →
  `#### Wrap offsets` bullets (all kept). Dropped: "mitcad#1259"; "older files read
  as before" (history: the reading of files without the fields; the standing rule
  "absent = 0" is kept). The `counted` code-word parenthesis kept as its
  explanation ("the face's own axis may point either way").
- 1434-1438 offsets JSON example → second example of the entry.
- 1439-1458 any other face / projection / direction: projected_emboss, file,
  direction reference kinds, must cross, raised along normals, top offset,
  walls along normals, nearest ahead else behind, refusals with message, face not
  changed in place, tool joined or cut → `#### Emboss by projection` + the entry's
  "The tool is a new solid … not changed in place" sentence. Dropped "mitcad#1091".
  Added: `more_faces` also makes it a projection (from 3047).
- 1460-1464 projection JSON example → third example of the entry.
- 1466-1470 projection written only when true; non-planar/cyl/cone needs neither;
  wrap default on cylinder/cone; projection keeps shape, wrap lengths → `#### Emboss
  by projection` bullet + `#### Emboss wrapped…` intro (the default and the
  comparison).
- 1471-1472 no face → intro bullet "No `face`" (+ code's message for a projection
  without a face, emboss.rs:234-236).
- 1473-1475 participants → intro `participants` bullet.
- 1476-1501 taper_angle: definition, range, sign, left out/written, planar/none
  (ExtrudeSide::taper, non-parallel plane takes none), wrapped (EmbossWrapSpec::taper,
  development offset, corners, edges drop, walls ruled, 10x10 example with numbers),
  projected (EmbossProjectSpec::taper) → `#### Emboss taper` (all kept; range
  message from emboss.rs:368-371 added). Dropped "mitcad#1547", "older files read
  as before".
- 1502-1526 collapsing wrapped taper: built as extrusion's taper on development,
  events resolved, h/depth map, foot/top on surfaces, side names kept, the
  TAPER_CLOSES_EMBOSS refusal with full message and detail and places, depth radial
  at any angle, narrowing taper ends only where nothing left, the triangle example
  (4.515 mm at -45, 8.047 at -30, inradius stretched by (50 + depth) / 50), the
  "cannot be built so" refusal → `#### Emboss taper`, paragraph and two refusal
  bullets. Dropped: "mitcad#1854", "mitcad#3868", "GitHub mitcad/Mitcad#1341"
  (ticket numbers; the numeric example is kept without the reference).
- 1527-1528 "A projected taper on a curved face whose top collapses fails as before
  (on a plane it is an extrusion's taper, mitcad#1851)" → `#### Emboss taper`, last
  paragraph, "as before" replaced by the code's messages
  (geometry/src/emboss_projection.cpp:726, 765, 781/795); "on a plane it is an
  extrusion's taper" → the projected bullet. Dropped "mitcad#1851".
- 1530-1533 taper JSON example → fourth example of the entry.
- 1535-1537 face names → entry, "Faces are named …" paragraph (verbatim).
- 1538-1564 tests → `#### Emboss imports and tests` (every test and what it checks
  kept, merged with the tests of 3069-3076 and 2916-2922). Dropped: "(mitcad#1259:",
  "(mitcad#1547)", "(mitcad#3868)" labels; "the reporter's design" → "a reported
  design".
- 1565-1567 .solidcraft and .f3d imports → `#### Emboss imports and tests`, first
  paragraph ("SolidCraft's emboss" reworded to "the file's embosses", same fact).
- 1569-1571 emboss vs wrap_body → entry intro, last sentence (link now `#wrap_body`).

### `## Knurls` (old 1573-1644)

- 1575-1576 what it is, menu path, COMMANDS link, DIN 82 / ISO 13444 → `### knurl`
  intro.
- 1578-1582 example → kept verbatim.
- 1584-1586 faces, outside cylindrical, refused hole wall / not cylindrical →
  `faces` bullet, with the code's messages (knurl.rs:193-203, 268-279) and two
  refusals from the code not in the old text (none selected, listed twice).
- 1587-1590 forms (RAA/RBL/RBR/RGE/RGV, 30 degrees) → `form` bullet verbatim.
- 1591-1598 pitch, series, count formula, 6..2000, knurl_size message, pitch given,
  remark → `pitch` bullet; added the "too fine" message (knurl.rs:163-166).
- 1599-1602 profile → verbatim bullet.
- 1603-1607 length/offset/location, default high_end, band past end refused →
  bullet; added from code: length > 0, offset not negative, offset without length
  refused (knurl.rs:205-232), `high_end` left out of the file (knurl.rs:118).
- 1609-1636 kernel construction, no sewing, ring cut 1.5 × depth, flat end faces,
  band ending inside face (teeth tops on going-on edge, split, end walls), glued
  otherwise, crossed cells no slivers, material refused, ids kept, face names,
  preview → kernel paragraph + bullets + names paragraph (all kept). Dropped
  "mitcad#4950", "mitcad#4994".
- 1638-1643 code and tests → kept verbatim.
- Dropped: heading's "(mitcad#4614)".

### `## Wrap Body` (old 1804-1905)

- 1806-1811 what it is, menu, beside emboss, tile/ring → `### wrap_body` intro.
- 1813-1817 example → verbatim.
- 1819-1829 bodies, neutral, axis (tolerances 1e-6 rad / 1e-6 mm, R), flip → bullets
  verbatim; added the code's empty-body message (wrap_body.rs:227).
- 1831-1838 the map and the plate example → kept; "t along the axis as before"
  → "t along the axis unchanged"; "its bottom 200 mm² as before" → "as in the flat
  plate" (same fact, wording without "before").
- 1840-1849 geometry (exact cylinders, planes, B-spline tolerances, checked valid,
  ids and names kept) → verbatim.
- 1851-1861 four refusals → verbatim.
- 1863-1871 remark with both messages and N w / 2π; "No Angle input: the axis sets
  the radius" → remark paragraph and `axis` bullet. Dropped: "(an Angle input is a
  later step)" (a plan, not behaviour).
- 1873-1884 kernel and model → verbatim.
- 1886-1904 code and tests → verbatim except "the reporter's tile of MitCad Cloud
  report 1945" → "a reported tile" (dropped: the report's number, a ticket-like id).
- Dropped: heading's "(mitcad#5024)".

### `## A free-form face's silhouettes traced without hiding` (old 1906-1965)

Not about this fork's names (drawing views / Project of a face): kept as
`## Silhouettes of free-form faces` with `### What a drawing view draws near a click`
at the end of the part, for the parent to place (it belongs to drawing-views).

- 1908-1909 "Follow-up of [Drawing picks asked again]" → "See also" link (kept).
- 1910-1912 timings "70 bodies took 38 to 50 s … 5 to 12 s a body" → dropped:
  history (the measurement that led to the change).
- 1913-1918 "were the outline edges of a hidden line removal of the face alone …
  the hiding … was run on every face" → dropped: history (old behaviour).
- 1918-1923 current outline: contour lines, OCCT contour search, B-spline walk,
  boundary edges once, one curve not pieces, "where it lies is unchanged" → kept
  (the last as history, dropped: "where it lies is unchanged").
- 1925-1928 MITCAD_DRAWING_TRACE → kept verbatim.
- 1930-1934 code and tests → kept verbatim.
- 1938-1940 "With the faster build … took up to 0.6 s … 1.5 s" → dropped: history
  (timings); kept "nearly all of it is in what the view draws near the click (the
  trace's `drawn`)".
- 1942-1949 per-place asking once per click, kept for others, round face
  exception, trace line → kept; "1500 to 2600 edges … on the threaded fasteners"
  dropped (a measurement of one design); "now" and "as before" removed ("asked
  as before" → "asked for each").
- 1950-1956 lookup by body, edge, face; "each of the view's 46 000 candidates was
  compared with every pick" dropped (history: old behaviour); "(the edges on a line
  not drawn grouped so since mitcad#5189)" → "grouped so" (ticket and "since"
  dropped); trace line kept.
- 1958 "Which candidates are kept … is unchanged" → dropped: history (a statement
  that behaviour did not change).
- 1960-1964 code and tests → kept verbatim.

### `## Tapers, Emboss offsets and decals on general cones and cylinders` (old 2851-2923)

- 2853-2858 follows the sketches-on-general-faces section; on a general cone /
  cylinder three things "are no longer refused" → `#### Emboss on a sketch on a
  curved face`, "On a general cone … or a general cylinder" (definitions kept);
  dropped: "no longer refused" (history). Link to the loft/sketch section replaced
  by the sketch-geometry link (the sketches on curved faces); the parent may point it
  at the general cone section once fork B names it (notes (c)).
- 2860-2865 Extrude's taper on any curved face (distance extent; "before, refused on
  all of them") → Extrude part: notes (e) for the extrude entry ("before, refused"
  dropped as history). Emboss's `taper_angle` tilt and sign; wrapped_emboss on
  revolution surfaces → `#### Emboss on a sketch on a curved face`.
- 2865-2886 general-face taper: developed::Lifted, taper.rs, nu, the two formulas,
  loops move by depth tan(taper), corners, back to the face, FaceRegion::tops,
  Kernel::face_emboss, wall lean, two refusals with messages → **Taper** bullet
  (all kept).
- 2888-2904 offsets on a general face: WrapOffsets::developed, Rotation, Along,
  Around (turn_rate, around / nu, around sin(a), a = acot(|nu|), right-handed,
  counted), loft-to-point face of revolution, flat face refusal → **Offsets** bullet;
  the refusal's message completed from emboss.rs:510-516 ("…: leave Around at 0 and
  move them in the sketch").
- 2906-2914 decals on general cones/cylinders → notes (e) (the `decals` query,
  another topic).
- 2916-2922 tests → `#### Emboss imports and tests` (the 4312 test file, the
  lifted.rs unit tests, geometry.face_rulings); its decal part goes with (e).
- Dropped: heading's "(mitcad#4312)", "mitcad#1547".

### `## Emboss onto several faces, New Body and New Component` (old 3034-3077)

- 3036-3046 more_faces: projected_emboss, EmbossProjectSpec::more_faces, file,
  shared edges, runs across, one solid, refusal message and person's wording,
  painted → `#### Emboss onto several faces`.
- 3047-3052 implies projection, one face for wrap/planar, each once, from an earlier
  feature, list without face refused, left out when empty, followed via faces_on →
  same section bullets; "(one face, as before)" → "(one face)".
- 3054-3058 mode new_body / new_component, Operation::NewBody, new_component(),
  face body left, participants refused → `mode` bullet of the entry intro.
- 3060-3064 example → fifth example of the entry.
- 3066-3067 Extrude's `wrap` one face only "as before" → notes (e) (extrude
  entry); dropped "as before".
- 3069-3076 tests → `#### Emboss imports and tests`.
- Dropped: heading's "(mitcad#4633)".

### `## Boundary Fill` (old 3078-3171)

- 3080-3085 what it is, code paths, add/edit, preview, Undo, persistence, the app
  command and link → `### boundary_fill` intro. Dropped "mitcad#457", "mitcad#2149".
- 3087-3092 two examples → kept verbatim.
- 3094-3100 solid tools only: cells, several solids; points in component
  coordinates; two points one cell warning → `cells` bullet and "With solid tools
  only" bullet. Dropped: "Such definitions mean what they meant before
  mitcad#2149: saved designs and `.solidcraft` imports do not change" (history; the
  standing fact that the `.solidcraft` import maps boundary fills onto the feature is
  kept as its own bullet, backed by the `boundary-fill` test design).
- 3101-3121 surfaces and planes: tools may hold surfaces, untrimmed, overlapping;
  plane reference forms; tools may be left out; four planes; region definition,
  BOPAlgo_MakerVolume; plane square, `<feature>:plane<i>`; open region message,
  places, leak search; point on a face fails; preview tool → `tools`, `planes` and
  "With a plane or a surface body" bullets + preview bullet. Added the on-face
  message from boundary_fill.rs:266-268.
- 3122-3131 operation, remove_tools → bullets verbatim.
- 3132-3135 names → bullet verbatim.
- 3136-3141 refusals and failures → bullet; added code messages
  (boundary_fill.rs:113, 130, 133, 351-352).
- 3143-3158 boundary_regions query: purpose, file, example, result shape, point
  per region, order, place forms, regions of faces for solids too → `#### Boundary
  regions query`: a `Query` table row (fields and result) + the example + the
  paragraph.
- 3160-3170 tests → kept; "solid tools alone unchanged" → "solid tools alone"
  (the "unchanged" is the history reading; the test still covers solid tools alone).

### `## Control cages of imported Form bodies` (old 3784-3820)

- 3786-3802 base feature body `cage`, example → `#### Control cages kept with
  imported bodies` (verbatim).
- 3804-3816 field meanings, saved, not evaluated, not in fingerprint, opens as Form,
  check failures → verbatim (link → `#forms-from-kept-control-cages`).
- 3818-3820 tests → `#### Form tests`.
- Dropped: heading's "(mitcad#1365)".

### `## Forms from imported cages` (old 3822-3866)

- 3824-3854 .3dm SubD, .f3d kept cages, uniform rule, ids, orientation, creases,
  corners, `form.create` kept_cage (where it is, center unused, active component,
  body stays, limit surface vs stored faces, not replaced), four refusal messages,
  import report `form_cages` fields and texts → `#### Forms from kept control
  cages`; the `kept_cage` primitive also added to the `form.create` row.
- 3856-3859 model side → verbatim.
- 3861-3866 tests → `#### Form tests`.
- Dropped: heading's "(mitcad#1757)".

### `## Form: subdivision surfaces from a control cage` (old 3868-3982)

- 3870-3879 what a Form is, code paths, architecture link → `### form` intro.
- 3881-3890 definition example → kept verbatim as the entry's first example.
- 3892-3914 field bullets → verbatim.
- 3916-3919 cage check messages → verbatim.
- 3921-3931 faces → `#### Form faces` verbatim.
- 3933-3948 commands table → `#### Form commands` table; every row kept.
  Changes: `form.fill_hole` and `form.bridge` lose "(mitcad#1941)"; fill_hole's
  "closed (whether the whole cage is closed now)" → "… after the fill";
  form.crease's "and the vertices no longer corners" → "and the vertices not
  corners"; added from the schema/code: plane segments default 1 each
  (core/model-api/src/form.rs:97), the `kept_cage` primitive (form.rs; schema
  core/mcp/src/schemas/form.rs:112-114), `name` default `Form<n>` (schema).
  Added three `"cmd"` examples copied from the commands' schemas
  (core/mcp/src/schemas/form.rs:138, 206, 248).
- 3950-3961 edits, symmetry, undo, refusals, preview → verbatim after the table.
- 3963-3966 queries table → `#### Form queries` verbatim.
- 3968-3981 tests → `#### Form tests` (with "mitcad#1941:" dropped).
- Dropped: heading's "(mitcad#1757)"; the heading's `form` and `form.*` listing is
  carried by the `### form` heading and the `Command` table's first cells.

### `## Midsurface` (old 4156-4262)

- 4158-4164 what it is, code, solid unchanged, app command and link →
  `### midsurface` intro; the link `app/COMMANDS-3.md#midsurface-mitcad2643` →
  `app/COMMANDS-3.md`, "Midsurface" (its anchor names a ticket). Dropped
  "mitcad#2643".
- 4166-4170 examples → verbatim.
- 4172-4176 body, pairs → verbatim.
- 4178-4208 walls, mid-surface → verbatim.
- 4210-4227 faces, thickness, query → **Faces and the thickness** paragraph, and
  `#### Midsurface patches query` (a `Query` table row with the result fields, the
  example, "from the stored result, no geometry computed", empty / refused).
- 4229-4245 warnings, refusals → verbatim (quotes as code spans).
- 4247-4261 code and tests → verbatim.

### Other-file fragments judged

- import-export.md `### Mesh bodies in surface operations` (lines 7-40): names
  `emboss` among the features that refuse mesh bodies. It describes the mesh-body
  rule, owned by import-export: MENTION only, left. The emboss entry links to it.
- sketch-geometry.md `### Sketches on cylindrical and conical faces`: mentions
  Emboss's Along Axis counting (line ~1805), "as Emboss wraps a sketch (the `emboss`
  section)" (~1824), Extrude "as Emboss wraps them … as an emboss's `taper_angle`
  does" (~1866-1870): mentions only, left. The bullet "**Emboss** without a `face`
  raises or sinks them on the sketch's face (…); a `face`, `projection` or
  `direction` of its own is refused." (lines 1879-1882) DESCRIBES emboss: its facts
  are in `#### Emboss on a sketch on a curved face`; proposed link replacement in
  ss-notes-C.md (b).
- `form` rows of owners.tsv outside this file: core.md `Queries` row (line 921, the
  design's parameter form query), parameters.md (Which components have options,
  Rules, Options of inserted components, Typed parameters and parameter forms),
  sheet-metal.md (Punch: a punch's form), holes-machine-elements.md (thread undercut
  forms), sketch-3d.md (Curve Through Points), documents.md (Cloud links, tutorial
  courses): all use the word "form" for other things (parameter forms, tool forms,
  shapes); none describes Form bodies. Left.
- sweeps-surfaces.md `## Knurls` prose row for `form`: the knurl's `form` field;
  part of the knurl entry.
- import-export.md `.3dm` SubD objects (line ~2348) links to the Form section: a
  MENTION; its anchor needs rewriting to `sweeps-surfaces.md#form` (notes (b)).

## Fork D: completeness check (patch, stitch, thicken, offset_surface, ruled_surface, extend_surface, trim_surface, untrim_surface, unstitch, reverse_normal, blend_surface, boundary_surface, match_surface, fair_surface)

Line numbers are of the old `reference/sweeps-surfaces.md` (the move's verbatim text). "→" names where each fact went in the new text; "dropped" items give the reason.

### Patch, Stitch and Thicken (3172-3186, intro)

- Three features of surface bodies, add/edit_feature, parameters, preview, Undo, persistence → `patch` intro (names stitch and thicken).
- What each does (patch fills regions or a closed loop of edges; stitch sews; thicken makes solid) → first line of each entry.
- Inputs: patches, a loft's `surface`, `delete_face` leaving the gap open, imported surfaces; meshes refused with link → `patch` intro; stitch/thicken say "Inputs and code: as patch's".
- None changes its input bodies but those a stitch sews or a thicken joins/cuts/intersects → `patch` intro.
- Files `features/patch.rs`, `stitch.rs`, `thicken.rs`, `crate::surfaces`, `geometry/src/surfaces.cpp` → `patch` intro; stitch.rs and thicken.rs repeated in their entries.
- Dropped: "(mitcad#456)" ticket number.

### patch (3187-3263)

- All six JSON examples → kept verbatim. The old prose called the open-tube example "the second example" and the sketch-line example "the third example"; they are the fifth and last block lines; reworded to "the fifth example" and "the last example".
- `profiles` bullet (regions as extrusion's, one planar face `<feature>:patch(<region>)`, normal the sketch's) → kept.
- `boundary` bullet: one face `<feature>:patch`; `edges` (names without `#k` resolve to every edge); `opening` (free edges definition, `index` default 0, kernel geometric order, exact faces); `open_boundaries` = `Kernel::open_boundaries`; `openings` beside `edges` or alone with link to Free edges; `PatchLoopSpec::openings` beside `PatchBoundary::Edges` → kept as a sub-list. Dropped "(mitcad#1955)".
- `sketch_curves`: entry form, planar or 3D, projected ones too, not `reversed`; order free; 0.01 mm join; G0 only; `continuity` for edges; `PatchLoopSpec::curves`; depends on sketches → kept. Old text said "not `chain` or `reversed`": `reversed` is refused in code (patch.rs:160); `chain` is not refused by the patch's check (see notes, contradiction 2), so "not `chain`" dropped. Dropped "(mitcad#1972)".
- Continuity bullet (g0 default, g1, g2, edge_continuity, g1/g2 need one face, `unsupported: …`, points mm) → kept; added the G2 → filling order 2 fact (from 2728-2731, which named "Patch's mapping"; code `geometry/src/surfaces.cpp:319-322`).
- Plane vs `BRepFill_Filling` bullet → kept, with a link to the tangency subsection.
- Both regions and loop: bodies order; loop body unchanged → kept.
- `stitch` bullet (default false, sewn within 0.01 mm, body keeps uid, solid where closed, unstitch example, face name kept) → kept. Dropped "(mitcad#1927)".
- Refusals: every one kept, split into "when added" and "when computed"; the quoted messages added from code (patch.rs:140, 142, 155, 161, 168, 174, 181, 207, 355, 359). Added from code: two continuities of one edge, a non-finite point.
- Added cross-links: patterns, the `.solidcraft` import (from 3344-3346), the application's message for sketch curves alone (from Guide curves of a loop, 4130-4133).

### stitch (3265-3289)

- Example → kept. Tolerance (mm; 0 = kernel precision 1e-6 mm) → kept.
- First body keeps uid; solid where closed; others consumed; faces keep names; faces meeting nothing stay → kept.
- Refusal of unsewn bodies with a closed one, exact message, bodies unchanged, only open edges sewn, solids touching/overlapping or solid+surface meeting nowhere refused, use `combine` join → kept; added the constant name `KernelError::STITCH_NOTHING_SEWN`. Dropped "(mitcad#4246)".
- One body alone / surface bodies meeting nowhere become one body → kept. Dropped "as before" (history).
- Refusals no bodies, body twice, negative tolerance → kept, with the messages from code (stitch.rs:47-52, 64, 68).
- The cli.stitch_solids_reported design remark (four patterned surface lofts meeting at corner points) → moved into the tests paragraph.
- Tests (from 3328-3346: surface_tests.rs, test_surfaces.cpp stitch parts, patch-stitch-thicken design, cli.stitch_solids_reported with its full description) → stitch's Tests. Dropped "(mitcad#4246, …)" number.

### thicken (3291-3326) and the shared tests (3328-3346)

- Example; surface bodies only, solid refused with its message; thickness along normals, negative against, `symmetric` half each side → kept.
- Surfaces stay hidden (link to face-features) → replaced by the merged subsection "Hiding the thickened surface bodies" (see the face-features fragment below).
- `operation`/`participants` as an extrusion's; join/cut/intersect without participants works on every body but the thickened (and meshes) → kept.
- Face names front/back/wall, `#k` → kept.
- Refusals 0, body twice, thickened body among participants; kernel failures → kept, messages from code (thicken.rs:62, 77, 81, 87-88, 126-127).
- Degenerated edge of a loft between curves that start at one point thickens → kept as a rule. Dropped "(mitcad#2584)".
- Parts touching only at points thickened part by part, solids joined, point-touching parts stay solids of their own; `new_body` one body holding all solids, parts stay one body → kept. Dropped "(mitcad#2600)".
- Symmetric: half-way offset first; C0 face thickened on the part of its surface over the face → kept. Dropped "(mitcad#2143)".
- Tests paragraph 3328-3346: surface_tests.rs (mock: bodies, names, refusals; loop of named and single free edges of an open tube) → patch Tests; test_surface_modelling.cpp test name → patch Tests; test_surfaces.cpp items split by feature (open box stitched/patched/closed and fill through a point → patch; stitch tolerance and the refused solids → stitch; thickening either side and both → thicken; input check on → patch); `.solidcraft` design `patch-stitch-thicken` (cli.import_solidcraft) → all three; `core/import-solidcraft/src/tests.rs` → patch and thicken; cli.stitch_solids_reported → stitch; `.solidcraft` import maps patches, stitches, thickens, with links → patch (links), stitch and thicken (one line each). Dropped "(mitcad#1955)", "(mitcad#4246 …)".

### offset_surface (3451-3463)

- Every fact kept (faces default all, `chain`, distance along normals, negative, 0 copies, face names, body unchanged, `BRepOffset_MakeOffset`, tight curvature fails). Added from code: a non-finite distance refused (offset_surface.rs:65-73).

### ruled_surface (3465-3493)

- Every fact kept (distance > 0, chains of edges+openings, no branching, `face`, four modes, flip, mitre/round corners, face names, sewn, refusals, kernel failures). Added: `mitre` is the default (ruled_surface.rs:51), refusal messages from code (ruled_surface.rs:79, 99, 110, 113, 126).

### extend_surface (3495-3571)

- Example → kept; two examples of the setback/To Object section added.
- Distance along the surface; negative = setback; `to` → intro and link. The old pointer "both in `commands.md`, 'Extend: a setback and To Object'" → a link to the subsection.
- Modes natural/tangent/curvature, `GeomLib::ExtendSurfByLength` → `mode` bullet.
- Body keeps id, faces names, one face each, sewn → intro.
- Parameter-range-only rule, `unsupported`, exceptions, solid refused, periodic onto itself fails → bullets; solid refusal message from code (extend_surface.rs:136-141).
- Trimmed plane (any outline, straight edges any direction, plane continued to the line, one face, every mode; curved edge takes the trimmed-boundary path; sides continue neighbours; mitre and filled corner when neighbour picked; square sides for reflex, < 15 degrees, crossing sides) → "Extending a trimmed plane". Dropped "(mitcad#1955)", "(mitcad#2056, GitHub mitcad/Mitcad#462)".
- Tests of the trimmed plane (three test names with their cases, cli.extend_slanted_plane_reported) → kept in that subsection.
- Past trimmed boundaries: natural, curved face trimmed inside range or edge not along a side; surface continued (analytic/B-spline/Bezier/offset; sphere stops at poles with its message); geodesic square to edge for `distance`; other edges stay; sides continue neighbours; mitre; inner corner or < 30 degrees unsupported; plane past curved edge in every mode; tangent/curvature keep refusing curved faces; sewing; 0.01 mm gap taken → "Extending past trimmed boundaries" (the curved-face refusal of tangent/curvature is in the entry's bullet). Dropped: "(mitcad#2525, GitHub mitcad/Mitcad#689 …)" numbers (the example "the rounded corners of an offset shell's outer rim" kept), "is no longer refused" (history → stated as what happens), "Faces extended along their sides as before" → "Faces extended along their sides" (history word only).
- Tests of that path (two test names, cli.extend_rounded_rim_reported) → kept.

### Extend: a setback and To Object (2366-2448)

- Intro "takes, since mitcad#3666 (GitHub …), a negative distance and …" → entry intro (history and numbers dropped).
- Examples → in the entry's example block.
- Setback bullet: all facts kept (strip width along the surface, mode irrelevant, geodesics, mitre with 15-degree limit, run ends at 15 degrees or more, square ends, `BRepAlgoAPI_Splitter`, pieces left out, id/names kept, sewn, all five refusals). The "`0` is refused (`must not be zero`)" → entry's refusals with the full message from code (extend_surface.rs:121-126).
- To Object bullet: all reference kinds, extension length rule (farthest + quarter + 1 mm, doubled up to three times), cut, piece kept; normal projection; curves/edges lying on the surface cut as they are (since mitcad#3735 → stated as the rule, with its reason: projection not across a seam); closed curve off a cylinder across the seam is projected and may be refused; faces/planes; three refusals; both/neither refused (→ entry refusals with messages); `extend_surface_to`/`ExtendTarget`; reference, recompute, missing reference → kept. Added from code: the edge giving no curve message (extend_surface.rs:209-211), the "up to itself" message (extend_surface.rs:105).
- Dropped: "Old definitions (a positive `distance`) read and are written as before" (history); "the default extent is a distance" (contradicted by the code: there is no default, see notes contradiction 4).
- Code and tests → kept; the test list's "positive distances unchanged" → "positive distances"; "since mitcad#3735 a step whose top …" → kept without the number.

### trim_surface (3573-3594)

- Every fact kept (keep points mm, at least one, nearest piece; tool kinds with `split_face` link; offset; extend default; sketch curves both ways along `direction`, sketch normal default; open chains lengthened as split_body's; pieces joined away from tool; id/names `#k`; refusals; kernel failure). "(mitcad#4509)" → replaced by a link to the solid-features section that describes the lengthening (the one that names it). Refusal messages from code (trim_surface.rs:95, 98, 101, 110-115). Added: a non-finite keep point refused (trim_surface.rs:101); `TrimSurfaceDef::curve_chains` (named in the solid-features fragment); a link to the extended-tool preview.

### untrim_surface (3596-3610)

- Every fact kept; refusal messages from code (untrim_surface.rs:79, 93-98).

### unstitch (3612-3622)

- Every fact kept. Added a cross-link to patch's `stitch` (the unstitch-then-patch fact lives in patch).

### reverse_normal (3624-3634)

- Every fact kept; message from code (reverse_normal.rs:69-74).

### Chains of edges (3636-3645)

- Fork B's section; linked from blend_surface, boundary_surface, match_surface, ruled_surface, Network curves. Not repeated.

### blend_surface (3646-3671)

- Every fact kept (one face `<feature>:blend`, from/to open or closed, closed seam start, g0/g1 default/g2, speed × (1 + bulge), bulge 0 plain, down to -0.9, stations 1 per mm 16-200, cubic/quintic, micrometre edges, `stitch` into from's body, to's consumed, no new body, `reverse_pairing` default false, pairing rule, own face and continuity, closed chains keep seam matching). Dropped "(mitcad#3464)". Added from code: the bulge refusal message (blend_surface.rs:100-105), bulge default 0, the side refusal prefix (blend_surface.rs:98-99).

### boundary_surface (3673-3732)

- Examples → kept. One face `<feature>:boundary` → kept.
- Curve kinds (sketch chain, edges, feature curve with links, point; "one of them") → bullet list. The list of curve features (Blend, Intersection, Helix, Isoparametric, Curve on Face, Offset, Composite) merged from 2549-2556.
- `boundary` bullet: closed loop, `BRepOffsetAPI_MakeFilling`, face or sketch plane continuity g0/g1/g2, no points; links → kept. The 4214 approximation fact → "A loop through several sketches", paragraph "The fill's continuity" (present tense; "other fills are approximated as before" → "approximated once"). Dropped "(OCCT port patch 4214, mitcad#4214)" ticket part; the port patch number is a file name and kept as "OCCT port patch 4214".
- Several bodies' chains within 0.01 mm → link to its subsection.
- `guides` bullet → link; "(mitcad#4714)" dropped.
- `u`/`v` bullet (counts, loft without v, point first or last, Gordon, Coons, every u crosses every v, run-on curves cut back, non-meeting pair named, no points with v, outer curves continuity, edges/face, to_face) → kept with links.
- Refused list: every item kept and extended with code messages (boundary_surface.rs:245-249, 272, 279, 288, 295-300, 339-343, 402, 437-441, 445-450, 451, 457-461, 466-470, 473, 504-530).
- Added: references and pattern link; Code and Tests pointers.

### A network meeting faces along its outer curves (1645-1723)

- Intro with the bridged lugs example (GitHub number dropped), the two JSON examples, all four bullets, the "How the surface is made" paragraph, the application paragraph, Code and Tests → "A network meeting faces along its outer curves". Dropped: "as before" twice (history: "g0 … is through the curve only, as before; a network without continuity is made as before" → "g0 … is through the curve only"; "A network without continuity is not corrected"). Added messages from code (boundary_surface.rs:504-530). The test names keep their file names (`…_4571_tests.rs`, `cli.boundary_network_continuity_4571`): they are code names, not ticket references in the text.

### Fill a Loop through curve features (1725-1802)

- All bullets → "Fill a Loop through curve features". Dropped: "GitHub mitcad/Mitcad#1623"; "and a loop that does not close, as before" → "and a loop that does not close"; "A network's refusals keep their words (`a curve of the network …`)" (history: the network's message is in "Network curves of curve features"); "Unchanged: loops of sketch curves and edges only (sketch curves cut at their joins and their portions, mitcad#3212, apply to loops of sketch curves alone), sketch-only guides, networks" → kept the standing rule "Sketch curves cut at their joins and their portions apply to loops of sketch curves alone"; the rest is history. The links to the 2198/4146 sections → the subsections exist in the same entry; the sentence keeps "the loop's order and closing as for sketch curves and edges".

### Network curves of single edges (2283-2297)

- → "Network curves": the entry forms, click order, app/COMMANDS.md pointer, test. Dropped: "The model read them so before; the definition is unchanged" (history).

### A network of arcs and straight lines (2510-2547)

- The reported shape (block, arcs and lines) → kept as the description. Fit rules (one degree and knot sequence, line weights 1, arcs weight 1 at crossings, shape kept, runs through every curve) → kept. Refusal 1e-3 mm with message and detail, same path for preview/feature/reopen → kept. Code, tests → kept.
- Dropped (fixed bug without a standing rule): "It was refused with `boundary surface: the curves cross, but no surface runs through them`, the detail `the surface fit stopped (curve compatibility failed at exact construction, …)`: the fit took a family with an arc only when every curve of it was an arc of the same kind. Two causes, both fixed …"; "Networks that were built before are built as they were."

### Network curves of curve features (2549-2591)

- All bullets, example, code, tests → "Network curves of curve features". Dropped: "GitHub mitcad/Mitcad#1346"; "A feature's curve in a `boundary` loop or among its `guides`, once refused here, is taken since mitcad#4714" → "A loop and its guides take features' curves too" (history).

### A loop over the edges of several bodies (2677-2753)

- Example, each fact of the joining (working copies, `join_chains_of_bodies`, 0.01 mm = Stitch's default and the import's geometric tolerance, vertex tolerances raised, the gap refusal with person and agent texts), edge-on-edge cut (`cut_at_joins`, parts between joins kept, curves on faces, the "more than one way" refusal with both texts), one-chain loops and sketch-only loops joined by the model, closed chain left to the filling, bodies unchanged, the panel, tests → kept. Dropped: "GitHub #1393", "(… of mitcad#224)", "as before" ("are joined as before" → "are joined by the model", with the link to the subsection that says how); "Unchanged: networks (`u`, `v`), loops of one body's chain or of sketch curves, Patch, Stitch and Blend Surface" (history). The G2 → order 2 paragraph (2728-2731) → "The fill's continuity" in "A loop through several sketches" (and patch's continuity bullet); dropped its history "`GeomAbs_G2` (3) was refused (`BRepFill : The continuity is not G0 G1 or G2`)" (fixed bug, no standing rule) and "Patch's mapping is mitcad#4172" (ticket number; the fact that Patch maps the same way kept with its code place).

### Patch and the corner patches keep their tangency at sharp turns (2755-2773)

- → subsection of the same title under patch: which fillings, plate approximated by B-spline, the sharp-turn situation, re-approximation with smaller patches (port patch 4214), limits 0.002 rad (patch) and half of 0.01 rad (corner patches), test. Dropped (history): "That approximation was checked for distance only: … turned … by up to 0.02 rad", "Now, as Boundary Surface's fill (mitcad#4214)" → "as boundary_surface's fill is", "where it turned by more before" in the test description; "A filling that keeps its tangency is approximated as before" → "approximated once".

### Patterns and mirrors of a Patch or a Boundary Surface (2984-3032)

- → subsection of the same title under patch (boundary_surface links to it). All facts kept (which patterns, which patches, body per copy, order, face names, material and appearance, adjust/identical, Table Pattern warning, Pattern at Points anchor, scaled pattern, stitched patch refusal with its message, other features' message, makes-no-body message, code, tests).
- Dropped (history): "Before, the pattern was refused: `Patch1 (F2) cannot be patterned or mirrored: a patch has no tool body` (a boundary surface's copies were refused alike at the replay)"; "stays refused, now in words" → "is refused, in words"; "Unchanged: `bodies`, `faces` and `components` objects, the copies of solid features and of a surface loft (mitcad#4049), and the body a stitched patch sews" → kept as "are copied as their own sections say" (the standing fact that they are handled elsewhere), number dropped.

### A loop through several sketches (3983-4035)

- Example, runs (join tolerance; "within the paths' join tolerance, mitcad#3563" → "within the paths' join tolerance, by the curves' size"), joining in loop order, the three cases with refusal texts, continuity against the plane, the application paragraph, code, tests → subsection of the same title. The first refusal text is merged with the person-facing wording from the sketch-projections fragment (see below): the person reads `… a curve ends with no curve going on`, agents the sketch and the point. Dropped: "The edges of a loop, the network and the definition's form are as before" (history).

### A network whose curves run on past their crossings (4037-4087)

- → subsection of the same title: all facts kept ("no longer needs" → "does not need"), both failure kinds with texts and details, the legend (extended from code with the feature curve and point forms, boundary_surface.rs:978-1000), code, tests. Dropped: "GitHub #609's" → "a reported network"; "with the new message" → "with that message".

### Guide curves of a loop (4089-4154)

- → subsection of the same title: example, every bullet, tolerance `kGuideTolerance` 0.01 mm, the three evaluation refusals with detail, the when-added refusals (rewritten from code, see notes contradiction 1), references, the application paragraph (Patch's sketch-curves message moved to the patch entry), code, tests. Dropped: "(GitHub mitcad/Mitcad#711)", "(mitcad#4714, …)"; "a loop without `guides` fills as before" (history); "GitHub #711" in the test text → "a reported bowl design".

### The face merge across a closed surface (4263-4283)

- Not one of fork D's names (it is about the face merge after booleans). Kept as a `##` section of its own, in present tense: periodic B-spline made by OCCT, port patch 2623 trims that one, the bowl rim/tab case, periodic on a copy so input bodies are unchanged, a failing merge left out; code and tests kept.
- Dropped (history): "now joins", "Before, OCCT made the surface a periodic B-spline and then trimmed the surface it started from to that period, past its bounds, and the merge failed; the result kept the faces as the operation left them (mitcad#2538)" → kept only as the reason the patch trims the periodic one; "a merge changed them in place" → "the merge leaves them unchanged"; "A merge that still fails is left out as before" → "A merge that fails is left out: the result keeps the faces as the operation left them".

### Shared "Tests (surface modelling)" and the `.solidcraft` mapping (3773-3782)

- → "Imports and tests of the surface features" under fair_surface (the parent may move it under `## Surface modelling`): the mapping list with link, and every test file/ctest kept.

## Other topics' fragments

### face-features.md "Thicken hides its surfaces (mitcad#3730)" — DESCRIBES thicken

- Every fact → thicken's "Hiding the thickened surface bodies" (commands that start a thicken, same undo step, `visible` false, `bodies` query, stays with names, Undo, `set_body_visible`, before/after comparison and its consequences, hidden or conditional bodies keep it, only `bodies` hidden, delete/suppress leaves visibility, `.solidcraft` import rule, code, tests). Dropped: "(GitHub mitcad/Mitcad#1299)", "(`visible_when`, mitcad#800)" number.

### sketch-geometry.md "A loop through several sketches: the face's edges on the curves (mitcad#2220)" — DESCRIBES boundary_surface

- → "A loop through several sketches", paragraph "The face's edges on the curves": edges on curves within 0.000001 mm, with or without g1, either way; surface follows edges as the fill approximates; G0 error measured before approximation, may understate; per-edge pcurve check with OCCT's maximum-distance checker; edge tolerance covers it; validity check. The kernel joining within the model's join tolerance, corners shared → kept (`join_within_model_tolerance`). Code and the test with its full description → kept in the subsection's code/tests.
- Dropped (history): "(mitcad#2257)"; "(see mitcad#2198; the tolerance since mitcad#3563, 1e-6 of their largest coordinate before)"; "the kernel's fill now joins them …, where it joined the curves of different sketches only within 1e-7 mm before. A loop whose sketches' curves ended between the two came out as a face whose edges did not share their corners; it now closes, the corners shared" → kept as "so the face's edges share their corners".

### sketch-projections.md "Portions of sketch curves and profiles assembled across sketches (mitcad#3212)" — the paragraph "Boundary Surface's loop" DESCRIBES boundary_surface; the rest describes `curve_loop.rs`, extrude/revolve/sweep/loft profiles (not fork D's)

- Its "Boundary Surface's loop" paragraph and example → "A loop through several sketches", paragraph "Curves cut at their joins" (sketch-curve-only loops cut before joining, `portions` allowed, the open-loop refusal in words with agents' detail, more than two meeting without a cut, guides and networks take no portions with both messages, a loop with edges not cut, the example and its explanation). The application's "Boundary Surface's Portions to Keep" → the application paragraph of that subsection. Dropped: "still fails as before, now in words for a person" → stated as the refusal; "A loop with a chain of edges is read as before" → "is read without cutting".
- The rest stays in sketch-projections (cutting rules, `portions` form and checks, profiles of curves): linked from the subsection.

### sketch-projections.md "Reference Faces and Reference Edges (mitcad#3200)" — only MENTIONS offset_surface ("as `offset_surface` copies them at 0"); left as it is.

### solid-features.md "The extended tool of a split or trim (mitcad#712)" — describes the preview of split_body, split_face and trim_surface together; shared, mostly the split features'. Left there; trim_surface links to it (one sentence).

### solid-features.md "Extend Splitting Tool lengthens open sketch curves (mitcad#4509)" — describes split_body, split_face and trim_surface together. Left there; trim_surface links to it and names `TrimSurfaceDef::curve_chains`.
