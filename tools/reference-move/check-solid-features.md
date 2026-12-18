<!-- SPDX-License-Identifier: MIT -->
# Completeness check of the solid-features rewrite (mitcad#5298)

`core/model-api/src/reference/solid-features.md` was rewritten into one entry per
feature type, command and query this topic owns (`owners.tsv`), current behaviour
only. This file is for the reviewer: for every old section of the topic and every
other topic's fragment of its names, where each fact went, or why it was dropped,
and the contradictions the code decided.

- "old.md:N" is line N of the old text: `git show 279d363db3:core/model-api/src/reference/solid-features.md`
  (the topic file as mitcad#5291's move left it, rebuilt from `dev`).
- The rewrite was done in five groups (A extrude and revolve; B patterns; C mirror,
  move, align, scale, move_occurrence, reorient_design; D combine, keep_pieces,
  remove_body, splits; E primitives, bounding_solid, envelope, fill_cavity, base,
  weld, the body commands and queries, bodies in general). Each group's contradictions
  and check follow.
- `#### Implementation of …` subsections are marked `<!-- mcp: internal -->`: code
  paths, functions, kernel internals and test names. Agents do not see them; the
  public API reference and the file keep them.

## Decisions of the assembly

Facts one group found in its old sections that belong to another entry, and where
they went:

| Fact | From | Placed in |
|---|---|---|
| Joins in a wall's plane beside another wall (an Extrude Join on sheet metal) | old.md:2186-2244 (group D's range) | `extrude` › `#### Joins in a wall's plane beside another wall`; code and tests in `#### Implementation of extrude` |
| A glued join's overlap check, chunked and in order | old.md:2165-2176 (group A) | `#### Implementation of combine` |
| The face merge after a boolean that fails on a closed non-periodic surface | old.md:5772-5781 (group A) | `#### Implementation of combine` |
| A Combine Join of sheet metal bodies | old.md:5327-5343 (group B) | `combine` › `#### Joins of sheet metal bodies`; tests in `#### Implementation of combine` |
| The `bodies` query's `material_from`, `default_material`, `default_material_from`, `appearance_from`, `default_appearance_from`, and the Material and Appearance tools' Default entry | old.md:2577-2617 (group B) | `## Bodies` › `### New bodies take their source's material and appearance` (checked against `core/model-api/src/analysis.rs:1749-1772`) |
| What a mirror shares with the patterns | group B's sections | `mirror`'s own text: a list of links to the shared subsections of `### Patterns` |
| Split for the print bed | old.md:5950-5958 (group E) | `## Splits` › `### Split for the print bed` |
| Replace Face onto a face of its own body (face-features' `replace_face`) | old.md:5757-5770 (group A) | appended to `face-features.md` as `## Replace Face onto a face of its own body` |
| Square notches rounded with a variable radius (a fillet fact) | old.md:3419-3433 (group E) | appended to `dress-ups.md` as `## Square notches rounded with a variable radius` (internal); "port patch 3500, after 3383" written as "an OCCT port patch" with the notes' path |
| A CAM setup's `stock_material` (a stray bullet a merge had left inside old "Extrude: the part of the profile without an end, …") | old.md:5734-5739 | appended to `manufacturing.md` as `## A CAM setup's stock material` (values checked against `core/mcp/src/schemas/cam.rs:103`) |
| The board insert's per-layer `Timing board <layer>.sweeps/.cuts/.union/.inside_check/.brep` lines | old.md:2178-2186 | dropped here: `manufacturing.md` ("The two copper sides of a board built side by side") already says each side's `.sweeps`, `.cuts`, `.union`, `.inside_check` and `.brep` lines are its own |
| A revolve axis square to the sketch plane is refused (added on `dev` after this rewrite began, merged in with `dev`'s final split) | `dev`'s solid-features.md, the revolve paragraph after "An axis that passes through a profile is refused" | `revolve`'s text after the same sentence, with the message checked against `geometry/src/revolve.cpp` (`check_axis`: `the revolve axis is square to the plane of profile <region>`) |
| "A feature whose faces come in numbered pieces (`#0`, `#1`) is built copy by copy, not once" | old.md:3664-3677 (group D) | dropped: superseded. `core/model/src/features/copy_once.rs:17-24` and `number_pieces` (`:470-560`) number those pieces as the copy-by-copy build does, which `#### Identical copies built once` states; the old sentence described the state before that |

Headings renamed after the groups' parts, because the reader splits a title on
" and " and took "Revolve" as a listed name (the feature lookup of `revolve` found the
subsection first): "Body edges as the profile of Extrude and Revolve" → "Body edges as
the profile of an extrusion or revolution", "Profile offsets of a solid Extrude and
Revolve" → "Profile offsets of a solid extrusion or revolution".

Tests whose pins changed (`core/mcp/src/reference_tests.rs`,
`core/model-tests/api/src/mcp_reference_tests.rs`): `rectangular_pattern`'s section is
its own heading under Patterns; `reorient_design`'s section is `reorient_design`;
"Joins that lose volume" is a level-4 subsection of `combine` without its number (the
lookup by the numbered title is gone with the numbers; the contents check uses
`Splits`); "Linked components shown by their envelopes" is level 4 under `envelope`;
the revolve check that an extended answer keeps an issue number is replaced by a
direct check of `without_issue_numbers` (now `pub(crate)`).

## Contradictions decided by the code (group A: extrude, revolve)

1. **`cut_scope` and linked or multiply placed components.** Fragments: old
   "Assembly scope for Extrude Cut" (old.md:469-473: such a definition
   "is disabled ... explicitly including one fails. This version does not create
   per-occurrence replacement geometry") against assemblies.md, "Assembly cuts"
   (an explicit scope that includes such an occurrence machines it there only).
   The code: `CutScope::machines` (core/model/src/features/extrude_scope.rs:319-339)
   treats a linked component, one inside a linked component and one with more
   than one path from the root as machined when included; the row reasons
   `MACHINE_LINKED` and `MACHINE_SHARED` (extrude_scope.rs:689, 693) say "check it
   to machine this occurrence". Written: left out of an automatic scope with those
   reasons and `assembly_cut`, machined when an explicit scope includes it.

2. **`profile_face` with thin walls.** Fragments: the extrude field comment says a
   face profile has "no thin walls" (core/model/src/features/extrude.rs:327, the
   doc comment of `profile_face`), old "Thin Extrude of a body face or body edges"
   (old.md:3519-3533) and old extrude's `profile_face` bullet (old.md:301-303) say
   `thin` with `profile_face` walls round the face. The code builds them:
   extrude.rs:1477 (`(Some(face), _, _) if self.thin.is_some()` →
   `face_wall_tool`, extrude/thin_source.rs). Written: thin walls around the face
   (the doc comment is stale; not changed here, docs-only branch).

3. **`profile_face` extents: To Next.** Old extrude's `profile_face` bullet
   (old.md:279-281) lists distance, symmetric, to_object, through_all, two_sides;
   old "Extrude To Next" (old.md:5689-5690) and "Profile offset of a body face's
   extrusion" (old.md:3963) say a face takes To Next. The code: `Extent::ToNext` is
   evaluated for face tools through `ExtrudeDef::face_tool` (extrude.rs, the
   `FaceSide::ToNext`, extrude.rs:2286, 2385, 2508). Written: every extent including To Next.

4. **What refuses `profile_offset`.** Old "Profile offsets of a solid Extrude and
   Revolve" (old.md:2836-2844: "without profiles or a face") against the revolve
   rule: revolve.rs:254-258 refuses it with `surface`, `profile_face` or
   `self.profiles.is_empty()` (so also `profile_curves` and `profile_edges`), and
   profile_edges.rs refuses it for body edges. Written: a revolution with
   `surface`, `profile_face` or without sketch profiles refuses it; an extrusion
   without profiles or a face (`profile_curves`, `profile_edges`) too.

5. **Taper Edges on thin walls and with a profile offset.** Old "Extrude's Taper
   Edges" (old.md:3816-3819) lists thin walls and a profile offset among the
   refusals, with a pointer that they "take Taper Edges since"; old "Taper Edges of
   Thin Extrude and with a profile offset" (old.md:3893-3920) describes them as
   taken. The code: extrude/taper_edges.rs `body_picks`, `WallSource`,
   `sketch_walls` build them. Written: taken; the refusals list keeps surface,
   wrap, `curves`/`profile_curves`/`profile_edges` profiles (profile_edges.rs
   refuses Taper Edges).

6. **Wrap and `direction`.** The old `wrap` bullet (old.md:259-267) does not name
   `direction`; old "A direction of its own" (old.md:604-606) says a direction is
   refused with a wrap. The field comment (extrude.rs `direction`: "Not with a
   start object or wrap") agrees. Written in the `wrap` bullet: no `direction`.

7. **Revolve's `cut_scope`.** The old revolve entry has no `cut_scope`; assemblies.md
   "Assembly cuts" says revolve takes it. The code: `RevolveDef::cut_scope`
   (core/model/src/features/revolve.rs:97-103), checked at revolve.rs:242-251
   (`cut_scope requires no legacy participant list`, `a surface revolution cuts
   nothing, so it takes no cut_scope`). Written: a `cut_scope` bullet in revolve.

## Contradictions resolved by the code: group B (patterns)

1. **pattern_at_points, a rounding whose copy at a target finds no edge.**
   - Fragments: old "A rim's piece repeated on a copy's other pieces" says Pattern at
     Points *refuses* such a target (`target k: no copy of the edges of … is on a body`);
     old "A rim's piece repeated by every pattern, with the real kernel" says such a target
     is *left out with the warning* `… is not repeated where the copies lack its edges
     (element 2)`.
   - Code: Pattern at Points places each target on its own and fails with
     `target {n}: {unreached}` when a place reaches nothing
     (`core/model/src/features/pattern.rs:3570-3583`); `repeat_dressup` reports "reached"
     with the warning when the rounding rounds edges of faces the pattern copies with it
     (`cut_differently`, `core/model/src/features/dressup_copies.rs:1383-1391`, then
     `Ok(true)` at the end), else returns false for a copy that lacks its edges.
   - Written: both, with the condition: refused unless the rounding rounds edges of faces
     the pattern copies with it, where the target is left out with the warning.

2. **Patterns of faces whose opening is not on one surface.**
   - Fragments: old "Patterns of faces whose openings lie on a curved face" says such a
     pattern fails with `the openings of the faces must lie in planes or on one surface of
     the body`; the later "…that bound no pocket or boss say what to use" and "…whose
     opening runs over two tangent faces" describe caps on two faces and the removal route
     with the message `the selected faces cannot be closed into a solid: …` plus advice.
   - Code: the old message is in no source file; `tool_by_removal` throws
     `the selected faces cannot be closed into a solid: the body's faces around them do not
     meet over them. ` + `kFacesAdvice` (`geometry/src/pattern.cpp:792-795`, `:809-823`).
   - Written: caps on a plane, on one surface, on two faces; else the removal, refused with
     the current message and advice; the old message dropped.

3. **Copies that add nothing: which features leave them out.**
   - Fragments: old `### Patterns` says rectangular, circular and path patterns leave them
     out and "Mirrors, scale patterns and Pattern at Points keep every copy"; old "…two
     tangent faces" says a pattern or mirror of faces whose every copy lands on the faces
     is built with a warning; Table Pattern is named nowhere.
   - Code: `leaves_out_coincident` is true for Rectangular, Circular and Path Pattern only
     (`core/model/src/features/pattern.rs:6004-6013`); the faces' self-landing warning is
     a separate check in the faces' path (`pattern.rs:3707-3718`).
   - Written: rectangular/circular/path leave such copies out; mirrors, scale patterns,
     Table Pattern and Pattern at Points keep every copy; the faces' warning stated as the
     faces' rule.

4. **`combine` with features.**
   - Fragments: old `### Patterns` ("A path pattern's `combine` and a circular pattern's
     also take `features` … rectangular patterns refuse `combine` with features") and the
     `combine` bullet ("bodies, and patterns of bodies among the features") and old "A
     circular pattern's copies of features join their body" ("a rectangular pattern keeps
     it for bodies only"; "Faces still refuse `combine`").
   - Code: rectangular: `check_options` refuses `combine applies to bodies and patterns of
     bodies only` (`pattern.rs:6583-6585`); circular and path refuse faces only with
     `combine applies to bodies and features only` (`pattern.rs:6962-6965`,
     `:7040-7043`).
   - Written: as the code, with both messages.

## Group C: contradictions and what the code decided

1. **align and `along`.** Old `### move, align, scale` (align paragraph) said a point
   goes "along one axis to a point or an edge: Point to Point's `along`", which reads as
   if `align` took `along`. Code: `AlignDef` has `bodies`, `from`, `to`, `flip`, `angle`
   only and denies unknown fields (`core/model/src/features/align.rs:47-58`); `along` is
   `MoveSpec::PointToPoint`'s (`core/model/src/features/moves.rs:111-120`). New text:
   align moves the whole way; a move by `point_to_point` with `along` moves along one axis.
2. **`pivot` default vs `pivot_kind` default.** "Free Move by values" said `pivot` is the
   origin when left out; "Free Move's Pivot" said with `middle` the pivot is `pivot`'s
   numbers and the panel writes the middle. Code: `pivot` is `#[serde(default)]` (origin,
   `moves.rs:82-83`), `pivot_kind` defaults to `middle`, and `middle`/`component_origin`
   use `pivot`'s numbers (`moves.rs:69-74`). No real contradiction: the model's default
   pivot is the origin; "middle" is what the panel writes into `pivot`. Written so.
3. **Mirror `compute` default.** Old `### mirror` said a mirror without `compute` works
   as `adjust` but reflects every finished tool, and also that one added or edited
   without it gets `adjust`. Code: `settle_compute` stores `adjust` only for mirrors of
   features (`core/model/src/features/mirror.rs:145-149`); `compute_option` gives
   `adjust` when none is stored, `rebuilds_reflected_tools` needs `adjust` stored
   (`mirror.rs:130-140`). New text: added or edited
   mirrors of features get `adjust`; one read from a file without it reflects finished
   tools until edited.
4. **`about_centre` on other objects.** Old text: "A mirror of bodies, features or faces
   keeps none." Code: `settle_about_centre` sets it to `None` for other objects
   (`mirror.rs:156-162`). Kept.
5. **move_occurrence's motions "rigid ones only".** assemblies.md said `move_occurrence`
   takes the motions of `move` (rigid ones only). Code: `MoveOccurrenceDef.transform` is
   the same `MoveSpec` as a move's (`core/model/src/features/occurrence.rs:104-106`) and
   every `MoveSpec` variant is rigid (`moves.rs:52-140`). New text: any motion of a move,
   all of them rigid.

Five decisions; none changed a documented behaviour beyond wording.

## Contradictions and gaps decided by the code (group D)

1. **combine, a scope with `new_component`.** Old "A Combine Cut across the
   components of an assembly" listed it as refused without words; code gives
   `a cut across the components of an assembly cuts them where they are, so it
   makes no new component` (core/model/src/features/combine.rs:969, used at
   :305). Written with the message.
2. **combine, a cut whose tools cover the whole target.** The old entry said
   only that the first piece keeps the target's id; the old 2979 section said a
   cut leaving nothing is "the body cut away completely" where the tool encloses
   it. Code: no piece left for the target removes it (`BodyChange::Remove`,
   combine.rs:518-521), subject to the enclosure check in
   geometry/src/boolean.cpp (`lies_within`). Written: the target is taken out of
   the design, only where the tools enclose it.
3. **combine, refusals missing from the old text:** `body F2.b0 is both the
   target and a tool` (combine.rs:325), `no tool bodies selected` (:321),
   `the union of the N tool bodies gave an empty result` (:745). Added.
4. **combine, the same tool twice.** Old: `body F2.b0 in O1 is listed more than
   once`; code formats the tool with `Display for CombineTool` (combine.rs:93-100:
   `F2.b0 in O1`, `F2.b0 in the root`, plain `F2.b0`) — agrees; kept.
5. **Fuzzy values.** The old sections give three ladders (unions 1e-4 to 1e-3 mm,
   joins that lose volume from 1e-5 mm, join tolerance 1e-5 then 3 and 10 times
   each power of ten). Code: geometry/src/union_groups.hpp:35,41
   (`kUnusedReach` 1e-3, `kUnusedStart` 1e-4) for wrong unions,
   geometry/src/pattern.cpp:88 (`kFuzzyStart` 1e-5) for unions within a
   tolerance, pattern.cpp:1412-1413 choosing between them. Not a contradiction:
   each path keeps its own ladder, written per path.
6. **keep_pieces refusals and warnings.** Old text lacked `the body has no solid
   or sheet to keep` (core/model/src/features/keep_pieces.rs:92) and the lost
   pick's reason `pick N: its face lies on no solid or sheet of the body` (:112).
   Added. `no pieces to keep selected` comes from `check_faces`
   (features/face_refs.rs:554, `no {what} selected`), a face listed twice from
   face_refs.rs:561 — agree.
7. **Remark texts** (old table abbreviated them with "…"): the full strings from
   combine.rs:852-865 are written.
8. **remove_body, a gone piece.** Old entry and old "Body ids" agree with
   remove_body.rs (`{gone}: nothing to remove`) and pieces.rs:584; kept.
9. **The extended tool with sketch curves.** Old "The extended tool of a split or
   trim" said a sketch-curve tool has no extended tool in the preview; old
   "Extend Splitting Tool lengthens open sketch curves" said the preview shows
   sketch curves too. Code: `extended_tools` (core/model/src/features/face_refs.rs:679-711)
   leaves out only body tools (:688-692) and shows every other tool, the
   `more_tools` ones included (split_body.rs:351-378). Written: curves are
   shown; `more_tools` shows every tool that is not a body (not only planes and
   faces).

## Group E: contradictions and unclear statements decided by the code

1. **fill_cavity, the box's margin.** Old "Fill Cavity" (5417): "the body's extent in
   the cap's frame, grown by 1 mm (or 1 % of the body's size)". The code grows the whole
   box by the larger of 1 % of the extent's size and 1 mm, and the seed's neighbourhood
   by the seed face's own size, at least 1 mm: `core/model/src/features/fill_cavity.rs:354`
   (`(extent.size() * 0.01).max(MARGIN)`), `:310` (`extent.size().max(MARGIN)`),
   `:184` (`MARGIN = 1.0`). Written so.

2. **Export colours, File › Export.** Old "The body colours of STEP, IGES and OBJ
   exports" (3591) says, in a "Before …" sentence, that File › Export gave STEP, IGES and
   OBJ no `colors`, which could read as no longer true. The application gives `colors`
   only for URDF and 3MF (`app/files/MainWindowFiles.cpp:3146`, `:3151`), and the model
   falls back to the body's look (`core/model/src/exchange.rs:2495`,
   `export_look_color`). Written: File › Export gives these formats no `colors`, so each
   body is written in its look.

3. **bounding_solid, a non-finite margin.** Not in the old text; the code refuses it
   (`core/model/src/features/bounding_solid.rs:51`, `the margin must be finite`). Added.

4. **weld, the groove angle range.** Old text: "a groove angle above 170°" refused; the
   message in the code says "from 0 to 170 degrees" (`core/model/src/features/weld.rs:362`,
   `MAX_ANGLE` at `:104`). Written as "0 to 170°" in the `angle` bullet; consistent.

No other disagreements among group E's fragments.

## Group A: extrude, revolve

New headings: `### extrude` with `#### Extrude's start and extents`, `#### Extrude To
Next`, `#### A part of the profile without an end`, `#### Extrude's tapers`, `####
Extrude's Taper Edges`, `#### A direction of its own`, `#### A body face as the
profile`, `#### Body edges as the profile of Extrude and Revolve`, `#### Thin Extrude
walls`, `#### Profile offsets of a solid Extrude and Revolve`, `#### An Extrude cut's
walls in sheet metal`, `#### Extrude's faces`, `#### Extrude's operations`, `####
Extrude's automatic operation`, `#### Assembly scope for Extrude Cut` (`##### Mirrors
and patterns of a scoped cut`, `##### Whole bodies of other components in an automatic
cut scope`), `#### Implementation of extrude` (internal); `### revolve` with `####
Implementation of revolve` (internal).

Every ticket number in the old text is dropped (not listed fact by fact below).

### extrude (old.md:7-374)

- JSON example → kept: extrude (first code block).
- `surface`, `curves` (surface extrusion, link to Surface modelling) → kept: extrude
  bullet `surface`, `curves`, link to the surface entry's subsection.
- `profiles` (regions of one sketch, a set, touching regions fuse and taper as one) →
  kept: extrude bullet `profiles`.
- `start`: profile_plane, offset (whatever flip says), object (plane/planar face,
  plane through point or line, measured from there, non-parallel start takes no taper)
  → kept: Extrude's start and extents.
- Start on a curved face (any surface, continued unless chained; projection along the
  direction where it first reaches from the profile's side; moved s along the normal;
  every line the same length; 0.1 floor under every letter; profile's side by the
  face's middle; whole cylinder starts where it faces the sketch, also off the normal;
  Join, Cut, New Body; no taper with its message; side up to an object only away from
  the profile's side; face not under the whole profile fails with message and places)
  → kept: Extrude's start and extents.
- extent with optional taper, sign meaning → kept: Extrude's start and extents.
- distance (negative other way) → kept.
- to_object (offset longer; goes toward the object, reached the other way; plate
  example; non-parallel start/curved face keep direction; neither way fails with
  message; parallel target plane message) → kept (Extrude's start and extents; the
  "keeps its direction" sentence moved to the start paragraph). `extrude_feature`,
  `turns_to_target`, `geometry/src/extrude.cpp`, test names → kept: Implementation of
  extrude.
- through_all (participants or all bodies, one way or both) → kept.
- to_next (bodies, first face, link) → kept: extents list + Extrude To Next.
- symmetric (d each way or total; `isFullLength`; negative by its size; zero refused)
  → kept; `isFullLength` and the `-CoverThickness / 2` .f3d case → Implementation of
  extrude.
- two_sides (side kinds, own taper, distance 0 leaves one side) → kept.
- `signed: true` (what Extrude panel sends, and Surface Extrude panel; the whole
  semantics, overlap message, negative beside to_object/through all, taper of the
  holding side, cap naming, Join/Cut/Intersect, profile_face alike) → kept. "since
  mitcad#3614" → dropped: history.
- Without `signed` (designs saved before, imports; sign does not turn; refusals of a
  negative side distance in add/edit/previews as number/parameter/expression with
  message; edit keeping negative passes; imports keep negatives) → kept ("designs
  saved before mitcad#765" → "designs that were saved without it").
- Negative taper closing (pyramid/ridge/cone, no cap, volume; holes lean the other
  way; ring ridge; round/convex hole apex; arcs without holes error message) → kept:
  Extrude's tapers.
- Resolved taper (section per height, mitred, topology changes; slot/gap fills, hole
  closes, profiles merge, neck/C strips end; names kept; whole-profile closing message
  with heights and places) → kept: Extrude's tapers. "Built as the prism with/without
  the wedge … pyramid at each corner" → kept: Implementation. "A profile whose walls
  neither meet nor vanish … tapered as before" → dropped: history (the plain taper is
  the default). Widening fuse with no solid → failed boolean, retried with tolerance →
  kept: Implementation.
- Taper kernel failure messages (both forms), walls' names and kernel words in detail
  only, edges as places, invalid-shape errors keep checker findings in detail → kept:
  Extrude's tapers; `BRepCheck_…`, "OCCT's offset of the near cap" → Implementation.
- Profiles of hundreds of edges (process end on Linux, port linking, valid solids or
  the taper's error, test `cli.taper_many_edges_reported` with its cases and the
  AppImage) → kept: Extrude's tapers (valid solids or the error), Implementation (port
  linking, tests). "once ended the process" → dropped: history (kept as the reason of
  the port rule).
- Taper on every curve (splines, ellipses, offset curves; draft leans planes,
  cylinders, cones only; ruled walls to the exact offset at d tan(taper), point to
  point by parameter; corners: crossing offsets end, parting offsets run along end
  tangents to the mitre, walls fan; side(<curve>), start/end caps; holes the other way
  for every distance extent and cuts; closing message) → kept: Extrude's tapers
  (OCCT names → Implementation).
- `<object>` kinds: plane, face (chained), body (through), point (references,
  parallel plane, offset), line (references, parallel plane within 1e-6 rad
  `LINE_ANGLE`, leaning message, circular edge message) → kept: Extrude's start and
  extents (`LINE_ANGLE` → Implementation).
- Hole's point/line, revolution takes neither (message) → kept.
- Point/line kept by name, follows the model, gone fails with messages, edit that
  removes it refused, own component, no object_links → kept.
- Body first face / curved face: profile may start inside; through a body; plane
  crossing the profile error → kept.
- `object_links` (bodies of other components, OccurrenceLink, as combine's
  tool_links, link; read and moved by placements; without link fails; link for no
  object refused) → kept: extrude bullet `object_links`.
- `thin` (location, thickness, thickness2, side2, curves; side 1/2 meaning; both;
  side2 for two-sided/symmetric) → kept: extrude bullet + Thin Extrude walls.
- `thin.curves` (path's curves, chain, no profiles; chains; T/cross one solid; closed
  chain sides; open chain left bend, straight one by first curve; sides; square ends;
  mitred corners; thick wall / fold fails) → kept: Thin Extrude walls.
- `thin.edges` (body edges, profile_face walls round loops, link) → kept: Thin
  Extrude walls.
- `flip` → kept.
- `operation`, `participants` → kept (bullet; results in Extrude's operations).
- `wrap` (cylindrical/conical face, as an emboss, arc length / development, grown
  along normals out or in, engraving with cut; profiles, distance without taper,
  profile plane, no thin or cut_scope; sketch plane parallel to the axis; faces as an
  emboss's) → kept: extrude bullet `wrap`; `Kernel::wrapped_emboss` → Implementation.
- `profile_face` (planar face, area with holes, outward normal, flip/negative;
  `Kernel::extrude_face`; name found each recompute, renamed warning link; upstream
  edit moves it; body read in feature's component; dependencies; every extent incl.
  two_sides of any sides with tapers; positive taper grows outside; up to object only
  along the normal; objects of own or other body; offset; prism trimmed, caps named;
  stepped block example; through all from the face, message; from face or offset;
  direction (not in the plane; distances, taper growth); refusals with four messages;
  thin walls round loops; two sides leave no face between, `mid(<face>)`; gone / not
  planar (message; curved only along direction without taper/offset) / mesh / several
  faces fail; no other profile taken; operations, automatic operation; face names
  `side(<edge>)`, `side(2)` for free edges, start/end keyed, examples) → kept: A body
  face as the profile (`Kernel::extrude_face`, `face_extrude.cpp` → Implementation).
- Faces paragraph (side, outer, inner, start, end; walls along curves outer/inner,
  tip0/tip1, chain caps; one side vs two-sided start/end; `startFaces`/`endFaces`;
  cap swap on one/two-side edits with everything it covers, in the edit's undo step;
  object faces get the cap's name; bent side face #0/#1; mid(<region>)) → kept:
  Extrude's faces (`startFaces`/`endFaces` → Implementation).
- Operations: new body per solid; join merges into first, untouched tool solid new
  body; edge/point touch → new body with the warning text, box places, preview
  warnings; same for primitives, forms, patterns, others; cut/intersect on each
  reached; through cut removes; split keeps body for first piece in geometric order,
  others new bodies, ids kept (link); millionth-volume needle stays as a lump; lumps
  cut lump by lump; no participant reached fails; wholly-inside participant kept whole
  with names → kept: Extrude's operations. "before, every piece of such a body was a
  body of its own" → dropped: history.
- Join of lumps (reached lumps fused, others stay, several solids held, merged body
  brings all lumps; same for primitives, patterns, mirrors…) → kept: Extrude's
  operations. "Before, the body kept only one of the solids…" → dropped: history.

### Assembly scope for Extrude Cut (old.md:375-547)

- JSON scope example → kept.
- context, root `C0`/`""`, absolute paths incl. nested, missing paths fail, no
  first-occurrence fallback → kept.
- automatic rules, exclusions persistent, joints, new intersections join, extent
  change never removes exclusion; explicit included, `[]` no targets; excluded_bodies;
  missing included target fails; bad exclusion paths/bodies fail; creators precede;
  discovery reads preceding state and later joints only; delete follows dependents;
  undo; repairable failures → kept (Targets paragraph).
- Exclusions are no references (dependents query, delete_feature with and without
  dependents, suppress/move after; exclusion of absent occurrence/body; delete drops
  the exclusion with an `info` notice, `target`; undo; real references keep
  dependencies, list; cut scope the only stored exclusion list, combine, split_body,
  moves, patterns, Section Analysis, interference) → kept.
- Only Cut activates; not with nonempty participants; dormant scope; initialize_on_cut
  semantics; automatic Join participants bookkeeping; local participants; dormant
  scope affects nothing, checked when reactivated; surface, face-profile, wrapped
  reject scopes; omitting keeps local behaviour → kept ("modern non-Cut" → "a non-Cut";
  "continue to reject" → "reject"; body-edge extrusions and surface revolutions added
  from the code/other sections; the participant message added from the code).
- Through All tool length (automatic: all discovered incl. excluded/disabled;
  explicit: included components' bodies, through entirely; *Saved explicit cut scopes
  read what they name*); To Next and Hole use every discovered body; target's local
  frame → kept (Tool length).
- No-target failure message, Flip hint condition and message, symmetric/both sides
  never hint, preview `flip_would_cut`, application turns Flip for a hand-chosen Cut
  → kept (No target; the preview part in the cut_targets paragraph).
- First surviving piece keeps id, others ids of the cut, ownership kept, link; atomic
  publish → kept (Pieces).
- Multiple paths / linked disabled, automatic skips with reasons, explicit include
  fails, no per-occurrence geometry → replaced by what the code does (contra-A.md #1):
  Linked and multiply placed components.
- Own component exception (one target at the context occurrence, every occurrence
  shows the result; eligible row with the note text; other occurrences no rows;
  explicit include at another occurrence fails; exclusions for other occurrences
  ignored; components below placed more than once disabled; mirror/pattern only in
  own component, link) → kept (The cut's own component; "disabled" → "left out as
  above").
- Parts that move through joints (whole paragraph: reason text, `joint_motion`,
  Affected components, explicit scope cuts it, app step, explicit marks no row, what
  moves, units, rules on shared paths, own component always cut, constraint sets do
  not count, occurrences no joint names) → kept (Components that move through joints;
  "as before" dropped: history).
- Inserted designs (automatic in the design it was made; insert_component link false
  and library copy → explicit scope with the listed components; excluded bodies stay;
  reaches nothing of the new design; Affected components unchecked; Paste New and
  copies keep automatic) → kept. "Before this, an inserted part's cuts also cut every
  body…" → dropped: history; "a design saved so keeps automatic scopes: its parts
  that move through joints are left alone" → kept as "an automatic scope a design has
  stored stays automatic (its components that move through joints left alone)".
- cut_targets preview example and rows/partial/membership/retained report/missing
  report/flip_would_cut/panel status line → kept.

### Mirrors and patterns of a scoped cut (old.md:549-584)

- All refusal cases with their messages, the component's occurrence as place, no ids,
  optimized compute with fillet/chamfer face copy, own component not eligible / no
  body left messages → kept.
- "An explicit scope that includes another component is refused where the mirror or
  the pattern is evaluated … (before, adding it was refused without names)" → kept as
  "The mirror or pattern is added and fails where it is evaluated"; the "before" part
  → dropped: history.
- Cuts without a stored scope "are repeated as before" → kept as "are repeated as any
  feature is" (a cut from a body face, a cut saved without one, a Hole).

### A direction of its own (old.md:586-609)

- direction field, flip/negative reverse, turns with patterns and Reorient Design,
  distances along it, start offset along the normal, taper growth and ruled side
  faces, circle's oblique cone, in-plane direction message, refused with start object
  or wrap, tapered side up to object unsupported, profile_face along it with its
  message, curved face only along a direction → kept. "as the FreeCAD import's pads
  along a custom direction are", the shear construction and `test_oblique` → kept:
  Implementation of extrude.

### revolve (old.md:611-677)

- Example → kept. surface/curves → kept (with the new-body rule and the curve
  feature's curve from the code field comment). axis kinds and `project_axis` → kept;
  `isProjectAxis` → Implementation of revolve.
- extent kinds (angle, full, symmetric "as .f3d designs measure it", two_sides with a
  negative a2 rule, not for a body face; to_object positive way, through a body to the
  last face with the ordering rule) → kept (the .f3d note and `test_to_object` →
  Implementation of revolve).
- object_links → kept (+ the refusal text from the code).
- operation, participants → kept.
- profile_face (as an extrusion's, `Kernel::revolve_face`, found by name, dependencies,
  extents, refusals, failures, faces, full turn no caps) → kept (refusal texts
  completed from the code; kernel name → Implementation of revolve).
- Profile touching the axis, touching regions united (the reason: two parts of one
  surface cut by the shared edge were merged back wrong) → kept as the rule "stay one
  face"; the history of the wrong merge → dropped: history. Straddling profile parted;
  axis through a profile refused; face names; full turn no caps; cap swap on second
  angle → kept.

### Body edges as the profile of Extrude and Revolve (old.md:2014-2078)

- All bullets (field, example, found by names, plane rule, closed loops, open/non-planar
  chains with messages, names, refusals, pattern copies) → kept (the cut_scope and
  project_axis refusal texts completed from the code). Code and tests → Implementation
  of extrude / revolve. "GitHub mitcad/Mitcad#1665" → dropped (ticket number). "The
  panels: app/COMMANDS.md" → dropped: duplicate (the app's sections link the reference).

### A failed taper's explanation and a glued join's overlap check side by side (old.md:2138-2185)

- Measured timings of `cli.taper_many_edges_reported.upper`/`.both` (90-170 s etc.) →
  dropped: history (measurements of one round).
- Taper explanation: 64 heights, side by side in batches of cores (at most 16), own
  copy of the face, first changed height in order, same explanation; far end's offset
  not made again → kept: Implementation of extrude.
- Glued join overlap check (256 points, 8 workers, same order, same result) →
  handoff-A.md #1 (combine implementation).
- Board insert timing lines → handoff-A.md #2 (not this file's topic).
- `cli.thread_alike_reported` times → dropped: history (measurement).
- "Results and the tests' expectations are unchanged" → dropped: history.

### An Extrude cut's walls in sheet metal (old.md:2438-2487)

- `sheet_walls` field, example, `square` (what the panel writes, rebuilt square, front
  and back losses through the thickness, through-cut rule, bends opened, rebuilt
  sheet, no material inside the cutter, leaning wall, valid sheet with Flat Pattern;
  pocket refusal message), `cutter` (message), without it (square in bends, sheet
  meaning lost), warnings with square/cutter (two messages, panel preview), other
  operation refused (message), Sheet Cut refusals end with Flip → kept. "(in a bend
  since mitcad#3377, see …)" → kept as a link to the sheet-metal section; "since" →
  dropped: history. "Without it (designs saved before): as before" → kept as "Left out
  (a cut saved without the choice)" plus a pointer to the sheet-metal warning
  section. Code (`features/extrude.rs`, `SheetWalls`, `sheet/rederive*.rs`) and tests
  → Implementation of extrude.

### Profile offsets of a solid Extrude and Revolve (old.md:2797-2875)

- Field and example, distance semantics (value, parameter, outward/inward, closed
  hole left out, zero builds exactly the same, kernel not asked) → kept ("the kernel
  is not asked" → kept as "builds exactly what the feature builds without one").
- How regions are offset (thin wall's outline, sharp corners, closed-up curve left
  out, lines/arcs/circles exact, others B-spline within 1e-6 mm; keys kept, next free
  occurrence; names kept) → kept (OCCT, `offset_outlines`, file names →
  Implementation).
- Sketch keeps its curves → kept.
- Only for sketch profiles of a solid (and a face, link), refusal messages, curved
  face sketch message → kept.
- Refusals: not a number, negative (on add/edit), nothing left, split, hole reaches
  outline, other; revolve across axis and round axis messages; axis check of the
  regions themselves; holes into the outline become part of it; holes into each other
  one hole → kept.
- Preview same as committed; table pattern row offsets again → kept.
- Tests and code → Implementation of extrude. "GitHub mitcad/Mitcad#975" → dropped.

### Thin Extrude of a body face or body edges (old.md:3514-3590)

- Planar face with thin (loops, sides, rise along normal, extents/start
  offset/direction, refusals with message; without thin the solid extrusion) → kept:
  Thin Extrude walls ("unchanged" → dropped: history).
- thin.edges (each once, refusals with five messages, chains, open chain rules, plane
  rule, straight run, Flip) → kept.
- Names c1… in order, named as a sketch's, no sketch; renamed found again; gone fails;
  five refusal bullets → kept.
- Pattern copy (Adjust), direction turned, mirror reflection kept → kept. Panel note →
  kept (short, with app/COMMANDS.md). Code and tests → Implementation of extrude.

### Extrude's Taper Edges (old.md:3785-3836)

- Field and example; side1/side2 rules; side without key; set contents (curves or
  edges), optional taper, sign; check refusals; Where Used label; evaluation failures;
  kernel leaning and refusals → kept. "as before" (twice) → dropped: history. "Thin
  walls … take Taper Edges since mitcad#4001" → kept as the thin-wall rules (contra-A
  #5). `ExtrudeSide::walls`, `wall_taper.cpp`, `KernelError::TAPER_EDGES_*`, code and
  tests → Implementation. "GitHub mitcad/Mitcad#1349" → dropped.

### Taper Edges of Thin Extrude and with a profile offset (old.md:3893-3935)

- Thin face edges (c<k>, both walls), thin.edges (c<k>, message), thin.curves, profile
  offset keys (added piece named after the one before; removed curve fails) → kept:
  Extrude's Taper Edges.
- Picks found again; one edge twice fails → kept. Thin-wall angle direction → kept.
  "Follow-up of …", "now also" → dropped: history. Code/tests (`body_picks`,
  `WallSource`, `sketch_walls`, `geometry.taper_edges` with its volumes) → kept:
  Implementation (the volume formulas → dropped: test detail, the test is named).

### Profile offset of a body face's extrusion (old.md:3936-3994)

- Field, example, what is offset (face area each recompute, outward/inward, hole
  closes, sharp corners), body keeps its face → kept: Profile offsets of a solid
  Extrude and Revolve.
- Names (side after body edge, caps after face) → kept.
- Extents incl. To Next and the footprint rule → kept.
- Kernel (`FaceExtrudeSpec::profile_offset` signed, bridge, `offset_sweep_face`;
  zero sends 0 and builds the same) → kept: Implementation (zero rule in public text).
- Refusals (not planar, nothing left, split face, hole reaches face outline, other;
  thin and revolve face refused) → kept. "Cloud report #1430" → dropped (report
  number). Code and tests → Implementation.

### Profile offset whose grown hole reaches the outline (old.md:4146-4187)

- Both messages, size rule (half the shortest gap, corners sooner, refused before
  made, the thousandth rule with each loop offset on its own, the message without a
  size), unchanged messages for nothing left and split, holes into each other → kept
  (the "a hole as the area inside it, never offsets loops that nearly touch" →
  Implementation). Translations (message templates) → kept: Implementation. Code and
  tests (with the 40 x 30 plate case) → Implementation. "Unchanged … as before" →
  dropped: history wording.

### Profile offsets of small circles and crashes inside the offset (old.md:4305-4341)

- Small circles offset as circles, inward of radius or more refused → kept.
- "Before, previewing such an inward offset ended MitCad" → dropped: history; the
  OCCT port patch 4364 and its document → kept: Implementation.
- A crash inside the offset is the feature's error `profile offset: …` in preview,
  add/edit, opening → kept; `detail::run` and the other operations that reach the
  wire offset → kept: Implementation. Tests → Implementation. "GitHub
  mitcad/Mitcad#1510" → dropped.

### Whole bodies of other components in an automatic cut scope (old.md:4342-4380)

- Rule, the cases (joint deleted alone and redo; as dependent stays; dragged/placed),
  excluded own component and machined occurrences, warning text and status, failure
  text instead of no-eligible, cut_targets row fields and reason text and
  `kept_whole`, Affected components turning explicit, explicit scope removes,
  own component's body removed in either, recompute rule and reopened design → kept.
  "as before" → dropped. Code and tests → Implementation.

### Extrude's automatic operation (old.md:4746-4826)

- Request field, failed preview carries it, two command examples, evaluation order,
  response field example, cut/join/new_body rules (start decision, sides, start
  offset/object, signed side, outside start = join, edge touch join with warning),
  marker/edit rules, visibility, ownership, preview equals def's, no stored change,
  cancel → kept. Application behaviour (new extrusion only, flip retry, edit keeps
  operation, model still answers) → kept (last paragraph). Contact test details
  (`enclosing_box`, `tool_contacts`, 0.000002 mm start, classification) → kept:
  Implementation; "cheap enough to follow a dragged distance" and "evaluated parameter
  values" → kept in public text. Only extrusion previews answer → kept; optional
  report data → kept.

### Extrude To Next (old.md:5634-5703)

- Field, example, bodies it ends at (participants/all incl. surface, mesh out; scoped
  cut; pattern copy Adjust; only bodies ahead; never turns round), where it ends
  (steps, cap names, inside start, parting along edges and cylinder outlines, other
  curved faces not used), recomputed with bodies, saved form, three error messages,
  start object refusal, symmetric/wrap/curved sketch, profile_face alike, panel
  labels → kept. "GitHub #674" → dropped. "as before" → dropped. Kernel
  (`Target::Body`, `trimmed`, `outline_walls`) and tests → Implementation.

### Extrude: the part of the profile without an end, and Replace Face onto a face of its own body (old.md:5704-5787)

- Part without an end: both messages with their conditions (To Selected Face, To
  Adjacent Faces, up to the body), places, detail, To Next's own message, the chained
  parting rule and the whole-sweep fallback message rule → kept: A part of the profile
  without an end ("now says" → dropped: history; the gap explanation kept as the
  reason of the parting).
- The stray **Stock Material** bullet (a CAM field, misplaced in this section) →
  handoff-A.md #5.
- Replace Face onto a face of its own body → handoff-A.md #3 (face-features'
  replace_face); "before, the merge … left the new faces apart" → dropped: history.
- A failed merge after a boolean operation → handoff-A.md #4 (combine implementation);
  "the reported design … failed" → dropped: history.
- Code and tests: sweep.cpp parts and extrude tests → Implementation of extrude;
  replace.cpp, boolean.cpp, `test_replace_by_own_spline_face`,
  `cli.extrude_replace_reported` → handoff-A.md #3/#4. "GitHub #674, mitcad#2538" →
  dropped.

## Other topics' fragments of extrude and revolve

- import-export.md, "Mesh bodies in surface operations": left (passing mention: mesh
  bodies as participants of many features).
- import-export.md, "FreeCAD import (.FCStd)": left (the import's mapping table).
- import-export.md, ".sldprt feature history": left (the import's kinds).
- sweeps-surfaces.md, "Surface extrude, revolve, sweep and loft": left (the surface
  modelling entry of `surface`/`curves`; the extrude and revolve `surface` bullets link
  to it).
- sweeps-surfaces.md, "Surface extrusions, revolutions and lofts of curve features",
  "Surface extrusions of curves as drawn", "Surface extrusions of 3D sketch curves out
  of the sketch plane", "Surface extrusions of a 3D sketch's reference curves", "Free
  edges as axes and along paths": left (surface-mode options of extrude and revolve,
  kept with the surface modelling entry, which the `surface` bullets link to; the
  `curves_as_drawn` field is named in the extrude bullet).
- sketch-projections.md, "Portions of sketch curves and profiles assembled across
  sketches": left (the shared field `profile_curves` of extrude, revolve and sweep; the
  extrude and revolve bullets name it and point to it).
- sheet-metal.md, "The warning of a cut saved before Sheet Walls": left (the sheet
  domain's warning for extrude, revolve, combine and hole cuts; linked from An
  Extrude cut's walls in sheet metal).
- sheet-metal.md, "Sheet Walls of Hole and Revolve cuts": left (shared with `hole`,
  and the bend rule of every cut); revolve's `sheet_walls` field and its refusal are
  in the revolve entry, which points to the section.
- assemblies.md, "Assembly cuts": left (assembly machining of linked and multiply
  placed occurrences); its stale "*Assembly scope for Extrude Cut* above" made a link;
  revolve's `cut_scope` is in the revolve entry, and the extrude scope section points
  to it.
- face-features.md, "Press Pull continued": left (the `face_run` query's feature ends).
- build.md, "Wood Joint": left (code names).
- core.md, "Adding a feature in the middle of the timeline", "References between the
  entries of a command array": left (examples of commands that use an extrude).
- manufacturing.md, "The two copper sides of a board built side by side; …": its
  citation of the old section "A failed taper's explanation …" now links to
  Implementation of extrude.

## Completeness check: group B (patterns)

New headings: `### Patterns` with `#### rectangular_pattern`, `circular_pattern`,
`path_pattern`, `table_pattern`, `scale_pattern`, `pattern_at_points`, `Copies that add
nothing`, `Fillets and chamfers among the features`, `Optimized copies of the faces`,
`Identical copies built once`, `Copies of a grid named by their cells`, `Where a pattern's
elements are`, `Patterns of faces`, `Patterns of surface features`, `Patterns of
components`, `Mirrors and patterns of sheet metal bodies`, `Implementation of the
patterns` (internal). "Impl" below = `Implementation of the patterns`.

### Patterns (old 690-999)
- example of the three types → kept: Patterns.
- modules and example files → kept: Impl.
- `objects` bodies/features/faces, features that leave a tool, fillets and chamfers → kept: Patterns (`objects`), with the refusal messages from the code (`not_repeatable`).
- faces with planar caps, boss joined / pocket cut → kept: Patterns (`objects`), Patterns of faces.
- pattern of patterns of features (products, inner first, copied once at the same place) → kept: Patterns.
- pattern of patterns of bodies (copies of bodies as before, `<pattern>.b<k>`, with `combine` joined, each copy scaled and skipped on its own; cannot be mixed with features) → kept: Patterns (message added from the code). "FreeCAD's MultiTransform" comparison → dropped: duplicate wording (the behaviour is stated).
- patterns of faces cannot be patterned again → kept: Patterns (`objects`, message from the code).
- `direction3` (third direction, numbering, counts, panel Direction 3, tests; key left out when absent) → kept: rectangular_pattern; tests → Impl; "reads and saves as before" → dropped: history (stated as "a direction left out is not saved").
- `axis2` (any axis, slots, products, numbering, counts, panel Axis 2, tests) → kept: circular_pattern; tests → Impl; "reads and saves as before" → dropped: history ("left out when not given").
- copies that add nothing (which patterns, which copies, 1e-5 mm, boxes, face points, left-out copy has no faces, partial overlap joined, mirrors/scale/PaP keep every copy, tests) → kept: Copies that add nothing; kernel calls and tests → Impl.
- quantities include the original, spacing/extent, negative distance, full turn / partial angle spacing, symmetric → kept: Patterns, circular_pattern.
- path distances arc lengths, `start`, `along_path`, `start_point` (nearest point, `.f3d` passes the centre) → kept: path_pattern.
- chain of sketch curves (joined as a sweep's path, arc lengths, turn about normal, first curve's tangent at a vertex, ends go on, closed chain goes round, ellipses and splines refused) → kept: path_pattern.
- path of a body's edges (any order, open/closed, exact curves, `tangent_chain` default true saved only when false, box example, sharp corners, names follow edits, the error) → kept: path_pattern; test → Impl.
- path's and circular's `combine` with features; rectangular refuses → kept: Patterns (`combine`), circular_pattern, path_pattern.
- signed distances (negative, symmetric with negative, zero refused) → kept: rectangular_pattern; panel Flip, `-(expression)`, arrows, Symmetric hides Flip → kept: Impl (application).
- `scale` (formula, centre, inner copies about own centre, not with fillets/chamfers/sheet features) → kept: Patterns. FreeCAD comparison → dropped: duplicate wording.
- `scale_groups` (numbering j, runs, formula, 2..n, divide, default) → kept: Patterns.
- `combine` of bodies (copy joined to original one after another, as a mirror's, id kept, untouched stays own body, pattern of that body) → kept: Patterns.
- `combine_any` (all of it, FreeCAD import sets it, refusal) → kept: Patterns; kernel contact test name → Impl.
- `scale_copies`, `scales`, `scale_center` → kept: Patterns (FreeCAD comparisons dropped: duplicate wording).
- `skipped_copies` (features and bodies; numbering; not 0; pattern of the pattern still places; bodies' ids) → kept: Patterns, with the code's messages. FreeCAD 1.0/1.1 remark → dropped: comparison with another product's behaviour, not MitCad's.
- Elements numbering, symmetric positions, rectangular element formula, `suppressed_elements` → kept: Patterns, rectangular_pattern.
- `compute` adjust (rebuild in place, primitives, extrusion to object / through all, face taken away, through all past the pattern's bodies, flange example, skip unreached, one boolean) → kept: Patterns (`compute`).
- identical/optimized, optimized with fillets → kept: Patterns (`compute`), link to Optimized copies of the faces.
- optimized leaves out pieces that do not fit (all conditions, judging, per piece per element, exceptions, applied again, all left out) → kept: Patterns (`compute`).
- pattern fails if no copy reaches a body → kept: Patterns (with the message from the code).
- consecutive features in one boolean (0.1 mm, conditions) → kept: Patterns; `MITCAD_NO_PATTERN_RUNS` → Impl.
- timeline order of copies (mirror of cut and boss example) → kept: Patterns.
- `original_bodies` (default, hole example, `.f3d` import sets it, copies of bodies the same pattern made count) → kept: Patterns.
- participants consumed by the feature (merged join, post example, several merged bodies, messages) → kept: Patterns.
- names `<pattern>:inst<e>(…)`, pattern of a pattern, grid by cells, bodies' ids → kept: Patterns, Copies of a grid named by their cells.
- preview `elements` → kept: Patterns.

### Fillets and chamfers among the features (old 1000-1084)
- every bullet (applied again, timeline order, edges by name with the example, by place within 1e-4 mm, faces by name only, rim pieces link, warning, hole + chamfer warning also when every element lacks, failure message, new face names, fillet on copied chamfer, flip of asymmetric sets, sorted order, operation order and fallbacks, failure messages, scale unsupported, thread, draft) → kept: Fillets and chamfers among the features.
- "(mitcad#4080: a grid's size changed, a magnet hole's copy crosses the end of the cell's floor)" → dropped: history (the report's case); the rule (a copy cut differently has its rim in pieces) kept.
- "Before, a draft among the features was refused (`a draft has no tool body`)" → dropped: history.
- vertex chamfer messages (`… lack the corners it cuts off …`, `no copy of the corners …`) → added from the code (`dressup_copies.rs:1409-1413`, `pattern.rs:4617-4627`).

### Optimized: copying the faces (old 1085-1131) → `Optimized copies of the faces`
- every fact kept (what the features did, solids moved, cut/joined in one operation, thousand pins, runs of features, features that make or remove bodies, seam support clipping, seam on a curved face not clipped, split face pieces joined again, names, removed material keeps names, kernel failure is the pattern's, `original_bodies` does not apply). Kernel call names → Impl.
- "until mitcad#2888 those faces of a pocket's copies had no names" → dropped: history.

### Identical copies built once (old 1132-1198)
- which patterns, when, chamfered sockets → kept.
- "A 7 × 6 grid … took minutes one copy after another" → dropped: history (motivation).
- what is taken, names, `#k` pieces and their numbering, kernel piece order → kept (kernel call → Impl).
- "Until then such a pattern was always built copy by copy (`a face the features made is split`)" → dropped: history (that message is in no source file).
- tangent rounding keeps the copy-by-copy build (why, a few hundredths of 300 mm²) → kept; the result check's message texts (`the copy at element … has no face … of area …`) → dropped as internal detail of the rejected build (the result is never shown: the copy-by-copy build is used); noted here.
- "(The removed material carries the names… until mitcad#2888 it had none…)" → dropped: history.
- booleans with all copies, compound vs union 0.1 mm, halves on failure, New Body ids → kept.
- result kept only where it is that build's body (all conditions), otherwise repeated → kept; "never a warning" kept; trace line, stage timings, `MITCAD_NO_PATTERN_COPY_ONCE` → Impl; "a tool Adjust moves rather than rebuilds … is not compared" → kept.

### Copies of a grid named by their cells (old 1199-1231)
- all facts kept (which patterns, name forms, kept names on count change, first row keeps `inst<i>`, `cell_names` default and edit, bodies/suppressed/skipped by element number, application asks for it, bodies do not, panel edit keeps, path pattern naming with the step lists). "as designs and scripts made before refer to them" → reworded: "Without it copies are named by element number" (current rule); "a design made before" → "an import, an older design" (what such a pattern is, not history of the code).

### pattern_at_points (old 1232-1291)
- objects bodies/features/components, ownership, cycle, originals remain, one translated copy per target, replays tools and roundings → kept.
- "An unreachable feature copy fails with its target number" → kept, with the message from the code.
- anchor automatic, `anchor` field, remove to restore Automatic, the four policies (threads: thread faces, copies on faces) → kept.
- `point` references, keep references, `occurrence` frame, empty path root, omitted feature's component, `context`, invalid path never falls back, edits recompute, missing references fail without stale copies → kept.
- duplicates refused, coinciding positions 1e-7 mm, other overlap, 1..10000 targets, reordering keeps uids, removing removes occurrence, suppression/rollback/failure unavailable to moves and joints, undo and files keep ownership → kept (messages added from the code: `point_pattern.rs:412`, `:728`, `a target point is not finite`).
- preview `anchor`, `mode`, `policy` values, `elements`, `instances`, `removed_instances`, shared body ids → kept.
- `released` → added from the code (`PointPatternDef::released`).

### A rim's piece repeated by every pattern, with the real kernel (old 1891-1932)
- rule serves every pattern of features → kept: Fillets and chamfers (list of patterns).
- the per-pattern cases (rectangular along the axis by name, copy off the rod warns; path turned / straight; Pattern at Points by name and the groove target left out with the warning; Table Pattern turns / places; Mirror with and without `edges_by_name`, square plane) → kept as rules: Fillets and chamfers ("found by name … mirror with `edges_by_name`", "a translation moves a copy along a cylinder's straight seam … whole copies come from turns", the warning) and pattern_at_points (target left out with the warning when the rounding rounds copied faces' edges); the test's construction (synthetic rod, area 1e-3) → Impl (test names); "its reported design covered Circular Pattern and Mirror only" → dropped: history.

### Patterns and mirrors of parallel-sketch Sheet Cuts across bends (old 1983-2013)
- what is repeated, re-derived across bends, two-face copy into one plane, each copy removes what the original removed, mirror about mid-plane onto the other flange, valid sheet, Flat Pattern cutouts after reopen → kept: Mirrors and patterns of sheet metal bodies (last bullet).
- module and function names → Impl.
- "Before, a copy was re-derived as a change of planar charts only … removed nothing" → dropped: history (the current order, `rederive_from` for Straight cuts, kept in Impl).
- "No command or field changed" → dropped: history.
- tests → Impl.

### A copy's rim across a rib with its seam on one arc (old 2307-2350)
- the case (two copies across a rib, seam on an arc in two edges) → kept as the rule: Fillets and chamfers ("A chamfered edge that is a piece of a longer edge …", rim chamfer across a rib builds, face named after the first piece).
- the route's internals (band off, merge of faces, why nothing was found) → kept: Impl.
- "the chamfer still failed there … the error shown was the kernel's …", "now also says", "as before", "Everything else is as before" → dropped: history.
- result one valid closed solid, every face named, 1e-6 → kept: Impl (the route's own check).
- trace switch and `--around` → Impl; code and tests → Impl. Import coverage numbers of the `.f3d` test (138 of 142 …) → dropped: a test's figures at one time, not behaviour.

### Patterns of faces whose openings lie on a curved face (old 2351-2372)
- tool of faces, caps, plane cap, cap on the body's own surface (slot in a round bar example) → kept: Patterns of faces.
- "Before, such a pattern failed with …" → dropped: history.
- "An opening whose edges lie on faces of more than one surface … still has no cap, and the pattern fails with …" → superseded (contra-B #2): the current routes (two faces, removal) and message kept.
- body not changed → kept. Test → Impl.

### Where a pattern's elements are (old 2488-2533)
- `element_points` (which patterns, coordinates, numbering, suppressed too), panel dots, arrows and rings at element 0 → kept.
- "it no longer works the place out from the transforms itself" → dropped: history.
- made copy's point, unreached copy keeps its point, otherwise the originals' box (all cases), `null` for components, kept in the result store → kept.
- code and tests → Impl.

### Copies of patterned features take their source's material (old 2577-2617)
- which new bodies record their source and from which body; show and weigh as it, follow live → kept: Patterns (last bullet).
- the `bodies` query fields and the Material/Appearance tools → handoff to E (`## Bodies`), linked from Patterns; Impl lists the fields and the tools.
- code names (`record_copies_source`, `EvalContext::pieces.made_from`, `made_from_*_holder`) → Impl / handoff. Tests → Impl.

### Two-sided rectangular patterns (old 2739-2796)
- `layout` values, default left out, example, grid's sum copies, two_sided runs, element numbering and what counts so, `cell_names` naming, own parameters, the three refusals → kept: rectangular_pattern.
- "as every pattern made before reads", "as before" → dropped: history.
- panel Layout, module, tests, reported-design test → Impl.

### Rectangular patterns to an object (old 2876-2947)
- all rules, formulas, refusals and failures → kept: rectangular_pattern (failure messages completed from the code: `pattern.rs:1171`, `:1177`).
- "Patterns saved with `spacing` or `extent` read and save as before" → dropped: history (the current rule — a spacing has `distance` and no `from`/`to`/`offset` — kept as a refusal).
- `path_pattern` with `to_object` refused → kept: path_pattern.
- panel, module, tests → Impl.

### Components in the patterns and Mirror (old 3169-3284) → `Patterns of components`
- examples, `components` objects, copies as occurrences, placement through `context` → kept.
- "GitHub mitcad/Mitcad#1094" → dropped: ticket number.
- references on other occurrences (fields, resolution, follow moves, path on another occurrence, refusal) → kept; function names → Impl.
- Mirror placement rule with the example; `about_centre` → kept (stated as the rule for the flag's values, not as history).
- Follow (all rules, message, must come before) → kept.
- Identity (keys, steps, allocation after every command, reuse, no numbering → none, recompute places, failure message) → kept; "now keeps none" → reworded present tense; function names → Impl.
- Refused list → kept, messages completed from the code (`component_pattern.rs:445-451`).
- tests → Impl.

### Where a path pattern's run starts and bends (old 3285-3359)
- `path_run` fields (start, start_length, direction, points, end, back, length, closed, bend), reported on failure, kept in store, example → kept: path_pattern ("Its run in the preview").
- copies are the original moved; straight row before the first bend → kept: path_pattern.
- copies turned half round (rule) → kept: path_pattern (`along_path`).
- "Before, it was an axis taken from the design's axes…" → dropped: history.
- path of edges starts at its first edge's start → kept: path_pattern.
- code, tests, reported-design test with its figures (75 mm, 116 mm, 457.080 mm, the fillet "built at its exact size … before 0.1 % smaller") → Impl (test names) / dropped: a test's figures and history.

### Patterns of surface features: a surface body per copy (old 4090-4117)
- which patterns, sheet tool, body per copy, adjust and identical, `new_body`/`new_component` sheet copies, identical copies not united, failure message → kept: Patterns of surface features.
- "Before, the copies went … without a message" → dropped: history.
- code, tests → Impl.

### Patterns of a surface loft with the real kernel (old 4118-4145)
- real kernel finds no solid in an open surface and calls it a sheet → Impl.
- a surface loft's copies are its stored sheet moved; Adjust = Identical; preview lists loft body and one body per copy → kept: Patterns of surface features.
- test construction and file saved by the ctest → Impl (test names); the details of the test's design → dropped: test description.

### A circular pattern's copies of features join their body (old 4258-4275)
- circular `combine` with features, touches → join in one operation, untouched stays own; faces refuse; rectangular bodies only → kept: Patterns (`combine`), circular_pattern.
- `.sldprt` import asks for it on the first body's feature → kept: circular_pattern.
- "before, they came in as bodies of their own and the stored bodies replaced the replay" → dropped: history.
- the `.sldprt` key `_combine_copies` and functions → Impl (functions); `_combine_copies` → dropped: an import-internal key name (noted).
- test → Impl.

### Patterns of faces that bound no pocket or boss say what to use (old 4381-4420)
- the report's story (Cloud report, triangle lofted to a point, "That message used the kernel's terms…") → dropped: history.
- removal route for openings over several faces, failure message with advice, causes (outside faces, tangent neighbours, extensions must cross), no-volume message, body unchanged, all four pattern types → kept: Patterns of faces.
- code, tests, reported-design test → Impl.

### Patterns of faces whose opening runs over two tangent faces (old 4470-4524)
- caps on two faces (edge or isoparametric line, 0.001 mm) → kept: Patterns of faces.
- what remains for the removal → kept.
- the report's case and "It was refused; it now builds…" → dropped: history (the rule kept).
- faces copies landing on themselves: warning, not failure; elsewhere still fails → kept: Copies that add nothing (and linked from Patterns of faces).
- `MITCAD_TRACE_FACE_TOOL` → Impl. Code, tests → Impl.

### A rim's piece repeated on a copy's other pieces (old 4586-4639)
- rim pieces `#k` with the tube example, the copy's whole rim, the search (moved middle / original middles, 0.01 mm, 0.8°, rigid motions and mirrors), rounded alike, only the two faces' edges asked, a copy cut differently keeps the warning, found by faces' names so `edges_by_name` mirror takes them, flip of two-distance sets, every pattern of features, Body/Face/Component patterns copy no roundings → kept: Fillets and chamfers among the features (Body/Face/Component: implied — those objects carry no fillets; stated in Patterns `objects`).
- "GitHub #1633", "found nothing there, and the rounding was left out at every copy…" → dropped: history.
- "Pattern at Points still refuses a target whose copies find no edge" → kept with its condition (contra-B #1).
- code and tests → Impl.

### Scale Pattern (old 4936-4976) → `scale_pattern`
- examples, formula, element 0, objects (not faces/fillets/chamfers/sheet), compute, original_bodies, combine, suppressed, names, pattern of it places scaled copies, factor positive, scale_center/scales/skipped → kept. `combine_any` listed for scale patterns from the old `combine_any` bullet → kept.
- the patterns' and mirror's `scale` → kept: scale_pattern (last paragraph) and Patterns.
- FreeCAD comparison → dropped: duplicate wording. Code and tests → Impl.

### Mirrors and patterns of sheet metal bodies (old 5261-5396)
- new body copies (sheet state carried, charts, domains' identities, fold example, face names, `sheet_reference`, tools work on it) → kept.
- joined copies (renamed domains, slot hash with all its details, upstream edits keep names, panel union, bend union with the chart mapping, rebuilt and checked, Flat Pattern, three refusals with messages) → kept.
- **Combine** of sheets → handoff to D (`### combine`), pointer kept.
- "Since mitcad#1462 the same holds for" → reworded without the number; overlays, patterns of patterns, Move between, `combine_any` → kept.
- adapter first, then the warnings (scaled, several bodies, partly, not a sheet); sheet_state invalid → kept.
- "Since mitcad#1558", "the last … since mitcad#1558", "as before" → dropped: history.
- tests (all three groups), reported designs of GitHub issues → Impl (test names; issue numbers dropped).

### Table Pattern: table_pattern (old 5960-5970) → `table_pattern`
- example, copy per row at its place with its values, fields, `inst<k>`, mount frame `row<k>`, link to docs/table-patterns.md → kept; field bullets completed from `TablePatternDef` (`core/model/src/features/table_pattern.rs:95-110`) and docs/table-patterns.md.

### A path pattern of one element of an earlier pattern (old 5990-6026)
- `inner_elements` (default, numbering, only those copies, plain features as usual), `.f3d` import use (≤ 8 elements, nearest the stored centre first, history picks), refusals (messages from the code `pattern.rs:1068`, `:1081`), out-of-range element fails with the count → kept: Patterns (`inner_elements`); example → path_pattern. Tests → Impl.

### A rectangular pattern of one element of an earlier pattern (old 6027-6064)
- the same for rectangular patterns, the `.f3d` import's order (after the read definition and the inner originals, in their order, ≤ 8) → kept: Patterns (`inner_elements`); example → rectangular_pattern. Tests → Impl.

## Other topics' fragments of group B's names

- sketch-3d.md, "Mirror and patterns in a 3D sketch" (`circular_pattern`, `rectangular_pattern` as `sketch3d` pattern types and `sketch3d.*_pattern` commands): left (passing mention: 3D sketch patterns, other names).
- linked-designs.md, "Mount Component: patterns, the features of a mount" (a `circular_pattern` definition of components inside `build_mount_edit`): left (it describes `build_mount_edit`'s `pattern`, not the feature type; links the pattern rules by its own text).
- `path_pattern`, `table_pattern`, `scale_pattern`, `pattern_at_points`: owners.tsv lists no fragment in another topic.

## Links fixed in other files

assemblies.md (Patterns of components), core.md ×2 (Where a pattern's elements are),
docs/sheet-metal.md ×3 (Mirrors and patterns of sheet metal bodies); title mentions in
app/COMMANDS.md (3), app/commands/PatternOptions.hpp, app/commands/PatternPlaces.hpp,
two test files' doc comments, core/import/docs/f3d-history.md.

## Group C: mirror, move, align, scale, move_occurrence, reorient_design

New entries: `### mirror`, `### move`, `### align`, `### scale`, `### move_occurrence`
(Feature definitions), `### reorient_design` (Commands).

### mirror (old 1292)

- Example (bodies, plane yz, combine, compute adjust) → kept: mirror (example).
- A pattern of one copy, element 1, `<mirror>:inst1(<face>)` → kept: mirror (purpose).
- Mirrored bodies are new bodies → kept: mirror (`objects`).
- `combine` joins each to its original when they touch → kept: mirror (`combine`).
- `combine_any` (as for patterns) to every mirrored body or image before it → kept: mirror (`combine_any`). Ticket number dropped.
- `original_bodies`, fillets and chamfers among the features as for patterns → kept: mirror (`original_bodies`, link to Fillets and chamfers among the features).
- Mirrored features take a pattern's `compute` → kept: Mirrored features rebuilt at their image.
- `adjust`: extrusion whose end depends on bodies rebuilt at the image (profile, start offset, direction reflected, end found again; boss to next face ends on face below) → kept: same.
- Rib/web depending on bodies (To Next, Extend Ends) rebuilt: curves and plane reflected, sides about reflected plane, rib flip/direction/far side, side 1/2 swap, web flipped, next faces found again → kept: same.
- Other tools reflected as finished body (extrusion by distances, primitive, rib/web by depth, hole, revolution); identical/optimized reflect every one → kept: same.
- Up to an object keeps its object; `identical` reflects instead → kept: same.
- Added/edited without compute gets `adjust`, stored (`MirrorDef::settle_compute`) → kept: same (function name in Implementation of mirror).
- Version flag: saved without compute works as adjust but reflects every finished tool until edited → kept: same, as "read from a design file without `compute`". Dropped: history ("a design written before mitcad#2430", "as mirrors did").
- Pattern with adjust containing a mirror with adjust rebuilds at each copy; mirror reflecting finished tool → pattern moves reflected tool; pattern identical/optimized moves every tool → kept: same.
- `.f3d` import maps compute; FreeCAD import gives `identical` (FreeCAD reflects shapes) → kept: same.
- Tests (`mirror_rebuild_tests.rs`, `cli.mirror_to_next`, `cli.mirror_to_next_reported`, `cli.mirror_rib_to_next`, `cli.mirror_pattern_to_next`) with what each shows → kept: Implementation of mirror. Dropped: history ("saved before", "a reported design") reworded as "stored without `compute`".
- `scale` and `scale_groups` as for patterns with two elements, image scaled about its own centre (FreeCAD's Scaled after a mirror) → kept: mirror (`scale` bullet; FreeCAD mapping in Mirrored features…). Ticket number dropped.
- Near-symmetric image: booleans slow/wrong; combine joins an image differing in at most half the faces only where it differs by > 0.1 mm; within 0.1 mm left out; nowhere more → body unchanged; others joined whole → kept: Images joined to a nearly symmetric body.
- `Kernel::join_near_copy` → kept: Implementation of mirror.
- `MITCAD_NO_NEAR_COPIES=1` → kept: Images joined to a nearly symmetric body.
- Added from code (not in old text): `scale_copies`, `scales`, `scale_center`, `skipped_copies`, `context`, `released` (mirror.rs:79-100).

### move, align, scale (old 1451)

- move example → kept: move.
- transform kinds `free` (matrix), `translate_xyz`, `translate_along` (axis, distance), `rotate` (axis, angle, right-handed), `point_to_point` (from, to, along), `point_to_position` (point, x, y, z) → kept: Motions of a move (with the `*_occurrence` fields from code).
- Moved body keeps id and face names; `copy` makes `<move>.b<j>`, faces `<move>:inst1(<face>)`; a copy that does not move is a copy and paste → kept: move (`copy`).
- Rotation/translation (move, align) placed as a location on its own shape (`Kernel::move_shape`), faces keep geometry and display meshes, view meshes nothing again, body before not changed; mirror/scale make transformed copy → kept: move (paragraph after fields); `Kernel::move_shape` in Implementation of move. Ticket number dropped.
- Point to Point along: `along` all (default, left out)/x/y/z, axes of the move's component (move_occurrence: parent of moved occurrences); keeps only that component, others exactly 0; cylinder example; several bodies to a face's level; copy same rule; `move_face` alike; other word refused; preview's motion reports points as resolved; test `move_along_tests` → kept: Point to Point along one axis; test in Implementation of move. Dropped: history ("as before").
- along example → kept.
- Points/axes of another component picked in an occurrence (`from_occurrence`, `to_occurrence`, `point_occurrence`, `axis_occurrence`, absolute path, `""` root), as `pattern_at_points`; move, move_occurrence, move_face take them; example → kept: Points and axes picked in other components.
- Resolution: in the component the path ends in, placed where the occurrence puts it at the feature's point of the timeline, taken into the feature's component through the occurrence the first path passes through, else first occurrence → kept: same (plus `parent_occurrence` step from code).
- Part moved in a parent used twice, picked through the second occurrence, lands there; other occurrences show the same new placement → kept: same. Dropped: history ("Before, the first occurrence was always used…").
- `parent_occurrence` when no path passes through the feature's component; Move/Copy writes it when used more than once; a path not ending in an occurrence of the component is not used, first occurrence is; example → kept: move_occurrence (`parent_occurrence`, example) and Points and axes… (resolution order).
- Root-level point of a move in a deeper component written with root path; without a path read as own component's geometry → kept: Points and axes picked in other components.
- Two copies told apart; move follows when either occurrence moves; point on an occurrence the feature moves is where it was before this motion → kept: same.
- Sketches/construction geometry must be in the path's component (`Sketch1 is in B, not in Root`); path leading nowhere fails → kept: same.
- Without an occurrence a reference is in the feature's component's coordinates; body of another component fails (`body F2.b0 (from Extrude1) belongs to Part; …`) → kept: same. Dropped: history ("as in earlier versions"). "Definitions are written back without the fields they did not have" → kept as "they are written only when set" (Motions of a move).
- Moving an occurrence a path runs through to another parent is refused → kept: same.
- Tests in `component_tests.rs` (seven names) → kept: Implementation of move.
- align example → kept: align.
- align `from`/`to` point/axis/plane rules, point onto plane along its normal only, axis onto axis (circle centres meet), plane onto plane normals opposite and origins together (face's middle); `flip`; `angle` about target axis or normal → kept: align (with align.rs's module text: nearest point of a line, face's usual axes).
- "along one axis to a point or an edge: Point to Point's `along`" → kept as: align moves the whole way; use `move` with `along` (contra 1).
- scale example; uniform/non_uniform along model axes; factors > 0; non-uniform makes B-splines, names stay → kept: scale.

### Mirror of Components about the centre of the contents (old 2245)

- What the old rule did (turned about the component's origin plane; a report's "diagonal" copy 14..19 → −19..−14) → kept as the rule for `about_centre` false/absent (turns about the origin plane, mirrors only the origin) and the Extrude-New-component example; dropped: history (the report, "now").
- Example with `about_centre` → kept: Mirror of components about the centre of their contents.
- Rule `R ∘ P ∘ S_c`, `c` box centre of bodies and occurrences' bodies at that timeline point (own coordinates; origin when none), plane square to the least-aligned local axis (X, Y, Z on a tie); rigid; step `[1, 0, 0]`; fills the mirror image's box whatever the plane (XY, XZ, YZ, `plane_occurrence`); exact image of a symmetric component; follows the bodies' changes → kept: same. Dropped: "as before" (tie order).
- `about_centre` flag: added/edited without it gets true (`settle_about_centre` in `Document::resolve`); saved without it keeps origin-plane copies until edited (joints keep places on opening); explicit false keeps origin plane; bodies/features/faces keep none → kept: same; function in Implementation of mirror.
- Unchanged list (rectangular/circular/path pattern, pattern at points of components, `.f3d` component mirrors, Build mount's bracket) → kept: same paragraph.
- Code (`mirrored_placement`, `contents_centre`, `MirrorPlane`, `envelope.rs#gather`, `placed_bounds`, `MirrorDef::about_centre`) and tests (five names, `assembly_policy_3657_tests.rs`, `cli.component_mirror_reported` with its expectations) → kept: Implementation of mirror.

### Coordinate System to Coordinate System; moved feature curves (old 3020)

- `frame_to_frame` for move, move_occurrence, move_face: start frame onto target frame, origin onto origin, axes along; point mapping → kept: Coordinate System to Coordinate System.
- Frame kinds: `coordinate_system` (Coordinate System datum, joint origin, construction plane, origin plane, derived part's mount frame); `origin` with `z_axis`/`x_axis` read as a coordinate_system feature reads them, what each may be, edge pointing away, X square to Z, left out for the component's own → kept: same.
- `flip_z`, `flip_x` (default false, left out), Y following, right-handed → kept: same.
- Frames are geometry of the feature's component or picked through an occurrence; the move follows the geometry (body follows another body's size) → kept: same (final paragraph before the examples).
- Example → kept.
- Refusals at check time with their messages (both ways, not at all, coordinate_system with axes, not a frame, Coordinate System checks); evaluation failure message; no preview `motion` → kept: same; also in What a move's preview reports.
- Moved feature curves: `curves` beside `bodies` (makes_curve features listed), bodies may be empty then, else at least one body; moved by the same transform (any motion); the move's own curve as `{"feature": "<move>"}`, pieces `<move>:curve1`…, makes a curve (light bulb, `feature_curves`); without copy the moved curve not listed (while before the marker and evaluating), with copy both; a feature naming the original takes it where it was; refusals (no-curve feature, listed twice); other component's curve fails → kept: Moved feature curves and move (`bodies`, `curves`). Dropped: history ("no longer lists" → "does not list").
- Example with curves → kept.
- Code and tests (`MoveSpec::FrameToFrame`, `MoveFrame`, `frame_to_frame`, `MoveDef::curves`, `coordinate_system::frame_from`, `check_frame`, `Document::feature_curves`; `frame_move_tests.rs`, unit test, `move-frame.mitcad-ui`) → kept: Implementation of move.

### Move/Copy frames in other components, offset and angle (old 3107)

- Occurrence paths of a frame's references (`coordinate_system_occurrence`, `origin_occurrence`, `z_axis_occurrence`, `x_axis_occurrence`, absolute, `""` root, left out for own component); read where the occurrence places it, taken through its occurrence on the picked paths; straight edge points away from the origin; follows the body's size and occurrence; must be in the path's component (`CoordinateSystem1 is in Base, not in …`) → kept: Coordinate System to Coordinate System.
- Paths kept as the move's other picked paths (Copy and Paste of a component, Make Component, replacement, `referenced_occurrences`) → kept: same.
- Save as Component fixes a frame reference outside the component at the marker (fixed plane with X `{"origin", "normal", "x_axis"}` accepted as a frame, flips folded in, offset/angle kept); point-and-axes frame keeps inside references → kept: same, with a link to linked-designs' section.
- `offset`/`angle` (values or expressions, mm/radians, default 0), after flips, along Z / about Z right-handed, on both frame kinds; slots `transform.from_offset` …; more than one turn warned → kept: same.
- Example → kept.
- Code (`placed_plane`, `placed_direction`, `plane_in`, `direction_in`, `frame_of`, `offset_and_turned`, `direction`, `Document::frame_now`, `replace_component/picks.rs`) and tests (`frame_move_tests.rs` cases, `move-frame.mitcad-ui` Target Angle/Offset) → kept: Implementation of move. Dropped: history ("now over any resolver").

### A mirror's images round only the edges they have by name (old 3482)

- `edges_by_name` (default false, written only when set); example → kept: Fillets and chamfers of a mirror's images; mirror (`edges_by_name`).
- Images round only edges they have by name (faces renamed `<mirror>:inst1(…)`, other features' faces kept); an edge whose other face the image does not stand on is left out without warning; default looks at the mirrored place (middle, direction, length) → kept: same.
- A fillet with none of its edges is repeated nowhere, no failure; drafts and threads repeated "as before" → kept ("either way"); dropped: history wording.
- `.ipt` import tries such mirrors with it first, then without (history tells); the file's example → kept: same.
- Code (`MirrorDef::edges_by_name`, `repeat_dressup`) and tests (`mirror_edges_by_name_tests.rs`, `an_ipt_mirror_of_a_fillet_tries_its_edges_by_name_first`) → kept: Implementation of mirror.

### Reorient Design (old 4827)

- Purpose (90/180/270 about X/Y/Z, wrong origin plane), one undo step `Reorient Design`, examples and result → kept: reorient_design (examples verbatim; result fields described from `ReorientReport`, document/reorient.rs:29-40). Ticket number dropped.
- `axis` + `degrees` (−90 is 270, counter-clockwise looking against the axis) or `plane` (xz: 90 about X; yz: 270 about Y); `xy` and turns of nothing refused → kept: reorient_design.
- Rewrite, not a move; unlinked components turn in their own coordinates → kept: What Reorient Design rewrites.
- Origin plane/axis references → turned counterparts or fixed plane/axis (examples); fixed geometry turns; positions/directions kept by definitions (hole points, split direction, surface picks, Move's and Move Face's matrix, coordinate construction geometry, joint frame overrides, Isoparametric Curve's At Point) → kept: same. Dropped: history ("since mitcad#1937", ticket numbers).
- Move's/Move Component's x, y, z go with their axes; reversed axis negated (own dimension parameter; shared one refuses) → kept: same (plus link to free-values axes from the free-values fragment).
- Emboss Along Axis/Around rule → kept: same.
- Sketch on origin plane → turned origin plane with own frame; on face/construction plane keeps plane, frame set from turned evaluation; sketch solving only in turned frame read from turned design without constraints/dimensions → kept: same.
- Imported body gets a Move after it (bodies named by own ids, `F1.b2` kept); base feature that joins/cuts/intersects refused; one without bodies gets no Move; invalid body turns as it is → kept: same.
- Split face pieces and numbered edges renamed after the turned design's numbers, piece by piece (box; edge's middle), feature by feature → kept: same.
- Occurrence placements `R · T · R⁻¹` (linked `R · T`), identity stays; joints, constraints, links follow → kept: same.
- Named views, section analyses' planes, placed lights turn; split features' remembered pieces; image references' planes; comments' free points and last known places; comments on faces/edges/bodies follow by name → kept: same.
- Faces, edges, bodies keep names; nothing else renamed → kept: same.
- Check before taken (feature failing incl. added Move; body box and centre of mass; occurrence); document unchanged; model-axis rules can refuse (cylinder axis, joint frame x axis); refusal messages for a feature, an added Move, a body → kept: Reorient Design's check and refusals.
- App preview on a command checkpoint (`begin_command`, `restore_command`, `discard_command`) and logged boxes; pointer to app/COMMANDS.md "Reorient Design" → kept: same (link to its real place, app/COMMANDS-2.md#reorient-design).
- Code (`core/model/src/reorient.rs`, `core/model/src/document/reorient.rs`) and tests (`reorient_tests.rs`, `cli.reorient_design`, `cli.reorient_pieces`, `iam.corpus_reorient.<part>` with corpus ids, nine parts) → kept: Implementation of reorient_design. Dropped: history ("since mitcad#4802").

### Other topics' fragments

- assemblies.md, "Component features" (`move_occurrence` paragraph: motions of `move` rigid only, named `Move<n>`, points on other components with their occurrences, point on moved occurrence where it was, `parent_occurrence`): moved → move_occurrence (and Points and axes picked in other components); replaced with a link. The example block and `capture_position` stay there.
- assemblies.md, "Free Move's Pivot: the middle, a component's origin or a point" (whole body: `pivot_kind` values and panel behaviour, `pivot_point` and `pivot_point_occurrence`, preview `free_pivot` motion, Save as Component freezing, two refusals, Move Face has no Pivot, code, tests, UI test): moved → Free move by values and its pivot, What a move's preview reports, Implementation of move; replaced with a link sentence (heading kept for that topic's worker). Dropped: history ("every free move of an earlier version", "as before"); the GitHub number.
- assemblies.md, "Free Move by values" (whole body: `free_values` for move, move_occurrence, move_face; value slots; motion formula; `pivot`; `axes` and Reorient Design / `reparent_occurrence`; refusal `a free move's axes must be a rotation`; `free` matrix kept until a value changes; several occurrences not split by `reparent_occurrence`; app, model code, tests): moved → Free move by values and its pivot, Motions of a move (`free`), Implementation of move; replaced with a link sentence. Dropped: history ("before, they wrote a `free` matrix…", "designs of earlier versions", "the reported 50 mm parameter" reworded).
- core.md, "Preview" (`motion` of move/move_occurrence: rotate, point_to_point, point_to_position shapes; app drag; move_face alike; failed preview still reports; two tests): moved → What a move's preview reports, Implementation of move; replaced with a one-line bullet and link.
- sketch-3d.md, "A 3D sketch's patterns: Reorient Design, deleted copies, arcs ending at one point" (the Reorient Design bullet: 3D sketch on origin plane / other plane, `at` kept and `position` turned, `frame_fixes`, mirror/pattern references rewritten with `Turn::reference`, `turn_pattern_refs`, frame axes, copies stay with originals, one undo step): moved → What Reorient Design rewrites, Implementation of reorient_design; replaced with a one-line bullet and link. Dropped: history ("Before, a 3D sketch on an origin plane stayed where it was", "which now takes"). The section's test `sketch3d_pattern_5038_tests` is also named in Implementation of reorient_design (left in sketch-3d.md too).
- face-features.md, `move_face` (link `#move-align-scale`): left (move_face is that topic's name); link retargeted to `#motions-of-a-move`.
- import-export.md, the upright turn of imports (link `#reorient-design`): left (import's subject); link retargeted to `#reorient_design`.
- import-export.md, "Moving what an import made" (`move_occurrence` of an import's component): left (behaviour of imports, the shared-definition rule).
- core.md, "Preview" `placements` bullet and `through` bullet, "The features that insert, move or join picks": left (passing mentions of `move_occurrence` among other commands).
- assemblies.md, "Components and occurrences", "Joints", "What recompute does", "Commands and queries", "Flexible subassemblies", "Drags start where the components are shown", "Assembly Pose", "Drags of an occurrence whose sketch lies on another component", "Constraint rows a later Move moves off", "Later solves leave rows moved off where the Move put them", "Rigid groups across levels act as one", "A pose changes no shape", "Moving an occurrence to another parent", "Free Move's Pivot" example, "Feature definitions" (joints): left (assembly behaviour around a `move_occurrence`; move_occurrence links to Components and occurrences and Joints).
- import-export.md, "STEP assemblies as components": left (passing).
- assemblies.md, "Assembly constraints" (`align` constraint kind), import-export.md "Mesh tools…"/"Align" (mesh Align), drawing-annotations, build, holes-machine-elements, sketch-geometry, sketch-3d, construction-measure mentions of `align`: left (other meanings of the word).
- All `scale` fragments (core "Values", sweeps-surfaces "sweep", app-and-agents, sketch-geometry "Scaling a sketch", assemblies, import-export "SVG into sketches", drawing-annotations, drawing-views, construction-measure): left (other meanings: sketch scale, drawing scale, profile scaling, pattern `scale` factor).
- All `move` fragments in drawing-annotations, drawing-views, documents, manufacturing, sketch-constraints, core "The features that insert, move or join picks", import-export "FreeCAD import (.FCStd)", assemblies "Component features" (beyond move_occurrence): left (moving annotations, files, cut sheet parts; import mapping tables).
- `mirror` fragments: import-export "Mesh bodies in surface operations" (passing), sketch-3d "Mirror and patterns in a 3D sketch" (the 3D sketch's own mirror): left.
- `reorient_design` mentions in other topics ("Reorient Design turns X" one-liners in core, sketch-geometry, sketch-projections, construction-measure, face-features, assemblies, app-and-agents, sketch-3d line 75): left: each says how the turn treats that topic's own object; the entry says other topics' entries describe this.

## Completeness check, group D (combine, keep_pieces, remove_body, splits)

New headings: see headings-D.txt. "impl" = `#### Implementation of combine`
(internal), "impl-keep" = `#### Implementation of keep_pieces`, "impl-splits" =
`### Implementation of the splits`. Throughout: ticket numbers (mitcad#…,
GitHub …#…) dropped; tests kept by name in the impl subsections, their
narratives (what each test builds) condensed to the names: dropped detail.

### remove_body (old 678)
- example, takes bodies out, `RemoveBody<n>` → kept: remove_body
- features before keep results, later reference fails → kept: remove_body
- body listed once → kept: remove_body (`bodies` bullet)
- gone split piece passed by with warning → kept: remove_body (with the message from remove_body.rs)

### combine (old 1367)
- example; join one body per disconnected piece; piece holding target keeps id; `one_body` → kept: combine (join bullet, fields)
- cut: first piece in geometric order, others bodies of combine, lump below a millionth, ids after upstream edit → kept: combine (cut bullet)
- intersect: common volume, empty fails with message also when touching, target inside tools as is with names → kept: combine
- empty result of bodies with material fails (`the join of 257 bodies gave an empty result`), keeps target and tools → kept: combine
- tools removed unless kept; faces keep names → kept: combine
- unchanged remark → kept: combine + A Combine that leaves the solid geometry unchanged
- `new_component` → kept: combine fields
- sheet metal join merges into one sheet → kept: combine
- tools in other components: occurrence entry, example, occurrence/context, OccurrenceLink, placements follow, once per occurrence, two screws, same body twice refused, consumed tool leaves its component once, target in combine's component, cut shows in every occurrence → kept: Tools in other components
- plain id / `tool_links` example, files of earlier versions and imports, `linked but not a tool`, missing link fails (`belongs to A`), Paste New / moves carry links → kept: Tools in other components (+ refusal list in combine)
- tests (link_tests.rs four tests) → kept: impl

### Body ids of a split's pieces (old 1704)
- every fact (which features, first time geometric order, remembering volume and centre, matching rule, factor two, quarter size, closest pairs, ties; split body keeps id, warning text and its lasting; gone body; unmatched remembered pieces, remove_body warning, others fail, coming back; never-split bodies; unmeasurable pieces; sides link; saved `split_pieces` example and fields `pass`, `size`, `volume`, `centre`, `gone`; file without it; no undo step, input of evaluation, cache reuse; `sheet_cut` geometric order) → kept: Body ids of a split's pieces
- "saved before mitcad#408" → dropped: history (rule kept: a file without `split_pieces` opens in geometric order)
- code `pieces.rs`, tests → kept: impl-splits
- `smaller_than` not offered → kept: remove_body (last paragraph)

### The extended tool of a split or trim (old 1776)
- preview with extend shows tool, `"tool": true`, `preview_tool_shape()`, `tool_instances`, same construction, clipped box 5 % / 1 mm, `more_tools` compound, none without extend / body tool / kernel failure, split unaffected → kept: The extended tool of a split or trim
- "with sketch curves as the tool, there is none" → superseded by old 4421 (sketch curves shown): written as the 4421 rule (curves shown); see contra note below
- only a preview makes it, every preview also from cache, kept in preview result not output/cache/store, recomputes/commits/imports do not → kept
- `Kernel::extended_tool`, `geometry::extended_tool`, `Evaluate::preview_tool`, `Cache::preview`, `Document::preview_state`, `Recomputed::preview_tool`, tests → kept: impl-splits

### Joins in a wall's plane beside another wall (old 2186)
- whole section → handoff-D.md 1 (to extrude's entry, title kept, link fixed in sheet-metal.md); "was read as …, the body stopped being sheet metal", "as before", the approver's decision and later ticket → dropped: history

### A Join of bodies that do not touch (old 2373)
- "instead of one body holding several separate solids (which a later boolean split…)" → dropped: history
- overlap/face touch fuse within join tolerance; edge/point touch stay apart → kept: combine (join bullet)
- all apart / mixed / overlapping → kept: combine
- target piece choice by box and named faces, first piece fallback, others `<combine>.b0`, kept after edits, target id follows its piece → kept: combine
- tools apart are piece bodies, keep_tools beside → kept: combine
- pieces are solids when kernel counts them and they hold all faces; surface faces / no count → one body; sheet join one body; other-component tools → pieces in combine's component → kept: combine, Tools in other components
- remark texts → kept: remark table
- imports `one_body`, which importers, its remark, panel writes none → kept: combine (+ importer details in impl)
- the `.f3d` design with 18 pieces falling back → dropped: history (the reason it exists)
- code, tests → kept: impl

### A Combine Cut across the components of an assembly (old 2618)
- example, where each target cut, frames kept, context in definition, tools no targets, keep tools/other tools/clearance as one-body, preview `cut_targets`, weld beads → kept: A Combine Cut across the components of an assembly
- refusals (four) → kept (with the new_component message from code, contra 1)
- `sheet_walls` any combine cut, refused elsewhere, square/cutter, adapter re-derives per component → kept
- "left out, as before" → kept as "left out, the tools' own walls" (field bullet)
- walls row texts and the fused weldment warning → kept
- code/tests → kept: impl

### keep_pieces (old 2686)
- purpose, example, pieces definition, result, picks found again, warnings/failure texts, refusals, preview `piece_choices` with `face`/`picks`, panel Type Separate Pieces → kept: keep_pieces
- "GitHub mitcad/Mitcad#907" → dropped: ticket number
- code (`keep_pieces.rs`, `connected_pieces`) and tests → kept: impl-keep

### A Combine Cut of Target Bodies picked one by one (old 2948)
- every fact (bodies beside included, one cutter many bodies, example, where cut, machined, definition body stands for pieces, walls, missed body remark, failing target fails all with row reason, gone body message, error names occurrence first, refusals four, kept through save/copies/Save Component as Design/moves, Extrude/Revolve/Hole may take `bodies`) → kept: A Combine Cut of Target Bodies picked one by one
- code `TargetScope::Explicit`, tests → kept: impl

### Joins and cuts across the seam of a face of revolution (old 3623)
- what a seam is, the kernel built faces wrong when a tool lay across it → kept as the rule (How joins and cuts are checked, "Seams of faces of revolution"); the kernel's mistake itself → dropped: history
- retry rule (0.01 mm, moved seam to widest free angle, 3 degrees, loops' edges split, names kept, result kept where valid, where no seam can be moved first refusal stands) → kept
- nothing changes for an operation that builds without it → kept (implied: only an invalid or failed operation is made again)
- glued join for a join leaving no solid, conditions, 1e-6 → kept ("A join that leaves no solid")
- GitHub #1264 vase, its numbers, Optimized result on the vase → dropped: history / reported example
- "Before, a pattern of features across the seam tried the build-once path…" → dropped: history; the still-true fact (pieces `…#0`, `…#1` not built once) → handoff-D.md 2 (to Patterns)
- code `moved_seams.cpp`, `run_operation`, `glued_join`, tests → kept: impl

### Split Body's pieces by the sides of its plane (old 3693)
- every rule (when sides count, take side id, exception for an older gone id, otherwise measures, examples of removed piece with message, other splits use measures) → kept: Split Body's pieces by the sides of its plane
- box 40x50x30 example → kept
- "This repairs a design saved after an earlier version gave the piece a new id" → dropped: history (the rule and its effect kept)
- "Nothing new is saved" → kept ("Nothing more is saved")
- tests → kept: impl-splits

### Combine Join without lines across flat faces (old 3743)
- GitHub #1333 folding stand story, its two lines, "now one face", top still has them (mitcad#3880) → dropped: history; the rule from the top's case (a step closed by a vertex of large tolerance keeps the faces apart) → kept: Faces on one surface merged
- merge rule (which unions, plane/cylinder/cone/sphere/torus, 1e-6 mm, 1e-9 rad, same facing, edge, names, only groups with changed faces, invalid groups stay apart with information not shown) → kept: Faces on one surface merged
- OCCT exact face merge limits (1e-12 rad, 1e-7 mm) → kept: impl
- real creases/steps/gaps stay → kept; "Cut and Intersect already joined this way, display styles unchanged" → kept as "as a boolean operation does"; "unchanged" wording → dropped: history
- `combine_any`, `Kernel::unite`, `geometry::unite`, `join_same_surfaces`, architecture link → kept: impl; tests → kept: impl

### A Join names the bodies its union lost (old 4188)
- "used to fail with … which did not say which body" → dropped: history
- kernel lists lost inputs (`inputs it lost: `, `UNION_LOST_INPUTS`, `union_lost_inputs`), points as places, unions made of others name their shapes, message stays → kept: impl (places: public text)
- message forms (one, several tools, several bodies, unnamed), panel/timeline, pointer paints points, detail ids, no-body failure is kernel's message, nothing stored, names read at evaluation, rename → kept: A Join names the bodies its union lost
- "reporter's design was not attached; rebuild…" → dropped: history (the test is kept by name)

### Extend Splitting Tool lengthens open sketch curves (old 4421)
- GitHub #1558 → dropped: ticket number
- applies to split_body, split_face, trim_surface with extend; chain rules (free ends inside outline, both outside, line/arc/ellipse/spline continuation, full circle, degree short, box 5 %/1 mm, what stays as drawn) → kept: Extend Splitting Tool lengthens open sketch curves
- names kept, `#k`, extend false, other tools unaffected, failure message → kept
- preview shows sketch curves, app logs `Preview extended tool:` → kept: The extended tool of a split or trim
- kernel functions, code, tests → kept: impl-splits

### Combine › Cut with a pasted and turned cutter (old 4525)
- the 0.87.0 report, the unavailable design → dropped: history
- the stages (paste_bodies, move_shape, tool_shapes, box made there) → kept: impl
- overlap proof's points narrowed to the other body's box (planar parameters, cylinder along axis, others whole) → kept: How joins and cuts are checked ("Overlapping bodies…")
- 5x5 grid stepping past 8 mm3 common volume, "now made again" → dropped: history
- refusal words for cut and intersection; Combine fails before changing a body, target and tools stay whatever Keep Tools → kept
- Intersect, scoped cut and Extrude cut share the boolean → kept ("These checks apply to every feature's…")
- "Unchanged: a cut that removes no material keeps the target … Keep Tools as documented; Join and Intersect as they were" → kept: remark section; "unchanged" wording → dropped: history
- code (`narrowed_to`, `common_ball`, `overlaps`, `merged_boolean`, `detail::shapes_overlap`), tests → kept: impl

### Join tolerance of imported designs (old 4640)
- `.f3d` import's tolerance (`geometric_tolerance`, 0.01 mm), why joins miss → kept
- the six widening rules with their examples (5.9 µm cap strip 0.0195 mm) → kept
- fuzzy ladder, exact first, farther tools apart → kept
- `"join_tolerance"` in the file, MitCad designs none → kept
- `Document::join_tolerance`, `set_join_tolerance` (one undo step), `Kernel::join_within`, tests → kept: impl
- "OCCT cannot orient them" → kept as "loose beside its solids" (kernel attribution dropped)

### Cuts within the join tolerance of imported designs (old 4685)
- widened cuts, the four failure kinds, why (section edges micrometres apart), smallest fuzzy, exact first → kept: Join tolerance of imported designs (third paragraph)
- `Kernel::cut_within`, tests → kept: impl; "named parts of mitcad#235" → dropped: ticket reference

### Joins that lose volume (old 4699)
- rule (less volume than a target by more than a millionth of its box on unshared faces, retried from 1e-5 mm up to join tolerance, exact stands otherwise, holding join is exact) → kept: Joins that lose volume (level 4, title kept for the pinned test and freecad.md's citation)
- the reported FreeCAD model's pad → dropped: reported example (history)
- test → kept: impl

### Combine's joins within the join tolerance; the .rvt import's tolerance (old 4716)
- `.rvt` tolerance 0.01 mm, why (faces within a micrometre) → kept: Join tolerance of imported designs; rail 1.2 µm example → dropped: example
- Combine's join widened (`Kernel::unite_within`) → kept (text) + impl
- seam-step cut repair → kept: How joins and cuts are checked ("A seam that steps"); thread helix example → dropped: example
- inflated vertex tolerances of roundings → kept: How joins and cuts are checked; "corner left open behind hundreds of mm" → dropped: example
- tests → kept: impl

### Joins that touch only another component's body (old 4977)
- every fact (own component's bodies, refusal text, no joining into placed components, the named-body error text and variants, three bodies then N more, how bodies are found, only a failed Join reads them, fallback message, panel) → kept: Joins that touch only another component's body
- `sketch` query `frame` paragraph → kept there (tangential; belongs to the sketch query: the sketch topic may take it)
- code, test → kept: impl

### Unions of many bodies and empty results (old 5199)
- grouping by boxes, wrong union definition, retry with 1e-4..1e-3 or join tolerance, failure messages, unused pieces stand, feature join retried and fails empty, Combine fails keeping bodies → kept: Unions of many bodies + combine
- GitHub #133 machine story → dropped: history (reported example)
- tests → kept: impl

### Near misses in a union of many, and cuts of bodies a micrometre apart (old 5237)
- 8 or more bodies, pairwise near misses ≤ 1e-3 mm, united first, then once → kept: Unions of many bodies ("Near misses")
- "Before, such places were found only by the union of all…" → dropped: history
- cut/intersection unused pieces retried 1e-4..1e-3 → kept: Unions of many bodies
- timings 35 s/25 s/0.3 s, back plates → dropped: history
- tests → kept: impl

### A union holds every body it joins (old 5498)
- check by inside points (halfway along inward normal, two deepest), missing body, mend by holds/misses, fuzzy 1e-4..1e-3, failure message, Combine names lost bodies, volume check kept → kept: A union holds every body it joins
- bodies wholly inside others left out first, inside test (box 1e-3, classifier 1e-6), taken only where it holds all → kept
- "Before, only a union that came out with no solid…" and GitHub #463 story (31 bodies, finned rods, the kernel's failure) → dropped: history
- code (`union_groups.cpp` functions, `pattern.cpp`), tests → kept: impl

### A join of faces that touch themselves a period apart, and why a union fails (old 5565)
- reported join now one body, cylinder without seam story → dropped: history; the kernel fix → kept: impl (port patch 2170, what it does)
- the reason rule (union without inside bodies is the reason; mends still tried, their failure not reported) → kept: A union holds every body it joins (third bullet)
- "Before the port patch …" → dropped: history; "now fails with `the union produced an invalid shape`; keeps target and tools" → kept
- tests → kept: impl

### A join that does not reach as far as its bodies (old 5602)
- rule (which joins, farthest point, 0.01 mm or four times join tolerance, kernel boxes then tight boxes, message, fails in panel/timeline, no retry) → kept: A join that does not reach as far as its bodies
- GitHub #641 pipe story, Mirror3 → dropped: history; port patch 2384 → kept: impl
- "The same Shell Sharp still fails, a follow-up" → dropped: ticket status
- tests → kept: impl

### A Combine that leaves the solid geometry unchanged (old 6065)
- remark as information in preview `remarks`/`info`, add/edit result, `target`; no warning, status ok, level null, not repeated → kept
- table (when / remark per operation) → kept with full texts from code
- bullets (overlapping says nothing, intersect miss fails, equal volume no proof, tolerance 1e-6 × area or join tolerance, place box, app shows remarks, logs, all features' remarks) → kept; `combine::UNCHANGED_TOLERANCE`, `MainWindow::noteRemarks` → kept: impl
- "The result and keep_tools work as before" → kept without "as before"
- tests → kept: impl

### Cut and Intersect of overlapping bodies the kernel leaves whole (old 6106)
- ball check, billionth of the box, dipping tool excluded, retry 0.0001..0.001 mm, both refusal texts, points where the other box is, touching tool alone, import tolerance retries → kept: How joins and cuts are checked ("Overlapping bodies…")
- two bowls example, "the reported pair combined right since 2934" → dropped: history
- code, tests → kept: impl

### A Combine cut's clearance (old 6142)
- every fact (cut only, value, example, grown copies, how grown, each where read, 10 mm pin → 10.3 mm cavity 0.15 past end, tools unchanged, names, left out or 0, refusals with texts, kernel failure text, preview/add/edit/recompute alike, panel Clearance) → kept: A Combine cut's clearance
- "keep their results"/"as before" → dropped: history wording
- GitHub #761 → dropped; `Kernel::offset_solid`, tests → kept: impl

### Combine of two bodies whose walls cross through both their poles (old 6177)
- the bowls give right bodies, "Since mitcad#2860 they failed" and the cause story → dropped: history (fixed bug); the fix → kept: impl (port patch 2934)
- "the checks of 2860 stay" → kept: How joins and cuts are checked
- tests → kept: impl

### A tiny real cut is a cut (old 6212)
- rule (faces leave boundary by > 1e-6 mm plus fuzzy and tolerances; volume > billionth decides; sphere cap and pin examples; touching/missing tool leaves alone and is refused) → kept: How joins and cuts are checked
- "Until now a smaller change… was refused" → dropped: history
- code (`target_changed`, `off_boundary`), tests → kept: impl

### Cuts and joins at a spline outline's closing point (old 6236)
- "cut and joined there as anywhere else" with the notch/boss/pad examples, "Until now…" and the causes → dropped: history (fixed bug); port patch 2979 → kept: impl
- the two refusals (cut leaves nothing unless enclosed; negative volume) with texts → kept: How joins and cuts are checked
- code, patch notes link, tests (incl. `cli.closing_point_hole_seam`, `cli.closing_point_pad_join_items`) → kept: impl

### Other topics' fragments of group D's names (owners.tsv)
- import-export.md, "Mesh bodies in surface operations" (combine, remove_body): left (the section is the mesh-body rule across all features); its combine refusal text and "remove_body takes mesh bodies as they are" → also stated in combine / remove_body with a link
- import-export.md, "IFC import" (combine): left (passing mention: the import writes a combine)
- import-export.md, "Mesh tools: … Combine …" and "Combine" headings: left (the mesh tool Combine, not the feature)
- sheet-metal.md, "The warning of a cut saved before Sheet Walls" (combine): left (the sheet-metal rule); combine links to it from `sheet_walls`
- sweeps-surfaces.md, "stitch" (combine): left (passing mention: solids are joined by `combine`)
- linked-designs.md, "Saving a component as a design" (remove_body): left (passing mention); remove_body links to it
- keep_pieces: no fragments in other topics

## Group E: box/cylinder/cone/sphere/torus, bounding_solid, envelope, fill_cavity, base, weld, clone_body, paste_bodies, copy_bodies, body_timeline, welds, Bodies

Every old section of group E (old.md line numbers), fact by fact.
"kept: X" names the new heading that holds the fact.

### box, cylinder, cone, sphere, torus (1586)

- JSON examples of the five types → kept: box, cylinder, cone, sphere, torus (example block).
- placed on the plane at plane coordinates, the frame a sketch on the plane has; height/axis along the normal, negative height against it → kept: same (`plane` bullet).
- `corner`/`center` coordinates as numbers or values, slots `corner.x` … `center.y`, follow parameters → kept: same (`corner`, `center` bullet).
- a plain number stays a number without a parameter → kept; "as documents and imports have always written it, so stored documents load unchanged" → dropped: history (compatibility framing; the rule "a plain number stays a number" is kept).
- the `feature` query gives a value's parameter name → kept.
- `operation`, `participants` as for extrude → kept.
- face names `bottom`, `top`, `side0`..`side3` (side0 at the corner's y, side1 at x + length, counter-clockwise), `side0` for curved faces → kept: same (Faces paragraph).
- Cone: a cone or frustum placed as a cylinder (plane and center, or at) → kept (`at` bullet, `radius`/`top_radius` bullet); `radius` base on the plane, `top_radius` at the height, 0 or left out: apex → kept; negative height turns it over with the base on the plane → kept; `symmetric` puts the base half the height below (above for negative) → kept; face names stable, fillet on the base edge follows → kept; `bottom` (none when radius 0), `top` (frustum only), `side0` → kept; refusals (negative radius, both radii 0, zero height, equal radii *that is a cylinder, use Cylinder*), a parameter changed into one fails with the same words → kept.
- `Kernel::primitive`, `PrimitiveShape::Cone`, `BRepPrimAPI_MakeCone`, the test list → kept: Implementation of the primitives (internal).
- ticket number (mitcad#689, mitcad#2239) → dropped: ticket numbers.

### bounding_solid (1635)

- examples → kept: bounding_solid.
- new body `BoundingSolid<n>`, box around bodies grown by `margin`, negative shrinks, no box left fails → kept.
- `bodies` empty/left out: every body of the component at its point of the timeline (an earlier bounding solid too) → kept.
- aligned with the component's axes, exact geometry (tight box of faces, not a display mesh) → kept; `Kernel::bounding_box` → kept: Implementation of bounding_solid.
- built with the box primitive, faces named as a box's (bottom lowest z, top highest, side0 lowest y, side1 highest x, side2 highest y, side3 lowest x) → kept (primitive call moved to the implementation subsection).
- bodies only read, rebuilt on every recompute, follows edits and margin → kept.
- a body listed once, of the feature's component; no bodies fails → kept (`bodies` bullet and the paragraph).
- patterns and mirrors cannot repeat it as a feature; its body can be → kept.
- tests → kept: Implementation of bounding_solid.
- added from code: the margin must be finite (bounding_solid.rs:51) → kept.

### base (1662)

- example → kept: base.
- bodies without history: imported files, .f3d bodies, the .f3d importer's fallback, `features/base.rs` → kept (the purpose paragraph generalised to "the imports' fallbacks"; the file in Implementation of base); added from the paste section: pasted bodies.
- made with `import_file` or the shape API, not by hand → kept (paste_bodies added).
- `bodies`: B-rep data format, zlib, base64, `compression: none`, `name`, `color` sRGB 0..1, `mesh` from STL/OBJ → kept.
- project store reference `sha256` → kept.
- linked design's body `material`, `appearance` ids, not changing the body → kept.
- `operation` new_body default, `<feature>.b<i>`, names made unique ` (2)`; join/cut/intersect with participants (all when empty) as an extrusion's → kept.
- mesh bodies only new bodies; placed by moved/turned occurrences measured where shown → kept.
- `replaces` semantics; the importers' fallbacks use it → kept.
- face names `<feature>:import(<j>)`, order, stable; edges/vertices follow → kept.
- `cage` per body → kept (in the `bodies` bullet).
- added: `source` bullet (from the example and the paste section: a file name or a label).

### Sketch commands / A source edge merged or split (1802, 1804)

- context heading `## Sketch commands` → kept as the context heading.
- a model change merging or splitting edges; a linked projection follows edges on the same carrier (circle/arc about one centre with radius change, line on one line) → kept.
- the four rules (source gone: edges between the faces, pieces by name; one carrier and one place for used points; span kept or becoming the piece; arc becoming a whole circle with the conditions and the 3D sketch exception) → kept.
- the information notice text, `projections[].successor`, follows at every evaluation → kept.
- none or several: keeps last geometry and warns (`lost`), `candidates`; `sketch.project_again` with `successor`; Project Again refuses without one; `candidate_curves` with `type`, `length`, `radius` → kept. "warns as before" → reworded "warns that it is `lost`" (history word dropped).
- the application's Project Again rows → kept.
- 3D sketches: converted sketches' kept projections; linked reference records with their notice; attachments at an end or the middle take no whole circle; several or none: fails with "the edge does not exist at this point of the timeline" and the agents' text lists candidates → kept ("as before" dropped).
- code files, the test list → kept: Implementation of a source edge's successor (internal).
- ticket numbers (mitcad#1784, #1794, #1550, #1543) → dropped.

### Copies that share the components below them (1933)

- `make_unique_sharing` semantics, the rules when a component must differ, `fill_component_sharing`, return value, one undo step, references kept, outer features follow the copy → kept: Copies that share the components below them (internal: a Rust document API, not a command).
- "`make_unique` copies everything below as before" → kept without "as before".
- the `.f3d` import's use of it → kept; "Before, each such copy copied the whole document below it and evaluated every copied feature again" → kept as the present rule ("so a copy neither copies the whole document … nor evaluates every copied feature again"); the "before" framing dropped: history.
- code and test → kept.

### Why a copy copies a component (1965)

- `sharing_blocker`, `SharingBlocker` variants with meanings, changes nothing, the `.f3d` import's trace → kept: Copies that share the components below them (merged, internal).
- code and test → kept.

### Envelope: the Box shape (2079)

- "GitHub mitcad/Mitcad#1664" → dropped: ticket number.
- examples → kept: envelope (example block).
- `shape` `wrap` default, left out when written → kept; "saved designs read and write as before" → dropped: history.
- the box: tight box of trimmed faces, square to the component's axes or to `orientation`'s frame, a turned body boxed as a turned copy → kept: Envelope's box shape; `Kernel::bounding_box`, `Kernel::transform_shape` → kept: Implementation of envelope.
- `offset` and the six per-side offsets, negative offsets must leave something → kept.
- `round` → kept.
- values with parameters, `set_parameter` → kept.
- result body, name, appearance, face names, `infos` box text, rebuilt each recompute → kept.
- refusals and failures with messages → kept.
- "Left out (mitcad#5019, for the approver): the smallest box at any angle, rounding the box's position, a cylinder shape" → kept as present limits (last bullet of Envelope's box shape); "for the approver" framing dropped.
- code and tests (`box_tests.rs`, `cli.envelope_box`) → kept: Implementation of envelope.

### New bodies take their source's material and appearance (2534)

- stored by id; result records `made_from` for patterns, mirror, Combine Any copies, pattern of patterns, Move/Copy copies, pieces of split/cut/combine → kept (`FeatureOutput::made_from`, `EvalContext::piece_ids`, `Document::made_from` → Implementation of the bodies' sources, names and links).
- takes material and appearance live, chain back, nothing written, undo/save/reopen keep only what the user set → kept.
- the lookups that follow it (`body_material` with `source` `body` and `made_from`, `body_look`, `appearance_set_by_hand`, `Document::body_appearance`: views, picture, 3MF/glTF/USDZ/URDF colours, print settings, masses, Center of Mass, lists) → kept (client-visible ones public, the Rust names in the implementation subsection).
- the `bodies` query's `material`, `appearance`, `made_from` → kept.
- own material/appearance stays; a copy made anew takes the source's; `set_body_material` with no material clears appearance → kept.
- the envelope's one-time hand-over, finding a copy's appearance through its source → kept (also in envelope's "new body" bullet).
- tests → kept: Implementation of the bodies' sources, names and links.
- ticket numbers (#3103, #1271) → dropped.

### Designs without bodies linked for their sketches and construction geometry (2360 → 3360)

- what qualifies as a skeleton and that it is taken instead of being refused → kept ("instead of refusing it as having no bodies" → reworded: the refusal remains only for a design with nothing to link).
- the linked component's contents (base feature without bodies, `linked_tree: true`, sketches with `frame`, curves and points with ids and `fixed`, what is left out, texts stay; construction features `fixed`; coordinates root's or the one component's; mount frames) → kept. `ExternalLink::feature` → kept: Implementation subsection.
- `references` record shape → kept.
- picking through the rules of other components' geometry → kept.
- `update_links`, `update_link`, Edit in Place behaviour, gained/lost features, `gone`, the message lines, an unreadable file, bodies gained → kept. `References::features` → kept: Implementation subsection.
- "Unchanged: a design with bodies (one that shows sketches or construction geometry: mitcad#3800, below), chosen parts, options, a copy, nothing to link (`has no bodies to show`); `link_check`" → kept, "Unchanged" reworded as "are linked as other designs are"; the "below" pointer to a mitcad#3800 section dropped (that section is not in this file).
- code and tests → kept: Implementation of the bodies' sources, names and links ("as before" in the test list reworded).

### Square notches rounded with a variable radius on cylinders and hollowed bodies (3419)

- both notch cases and how they are rounded, the port-patch doc path, tests → kept: handoff-E.md item 2 (a fillet fact; ready text as an internal section).
- ticket number → dropped.

### Copies' looks and body names of a linked design (3435)

- linked insert forms (with components, options, chosen parts) give shown bodies their looks → kept: Looks and body names of a linked design's bodies.
- made-from bodies take the source's material and appearance from the evaluated design, order of own/component default/face appearances, library and derived parts the same, later source change through `update_link(s)`, set looks stay → kept.
- names from the design (`BaseBody::name`, `body_names`), no generated names, unique within a component (`Louver (2)`), two components may share, re-read rules, `rename_body` names stay → kept.
- "a link saved before this" read again once with the line `<component> takes the body names of <file>` → kept as the present rule (a link whose bodies show a generated name or none where the design names them); "saved before this" framing dropped: history.
- library parts and boards keep their naming → kept.
- code and tests → kept: Implementation subsection.
- ticket numbers (#2209, #2695, #2130, #3103) → dropped.

### The body colours of STEP, IGES and OBJ exports (3591)

- `export` writes every body in a colour, the four-step order → kept: Body colours in STEP, IGES and OBJ files.
- "Before, a body without a `colors` entry … was written uncoloured" → dropped: history. The still-true part "File › Export gives STEP, IGES and OBJ no `colors`" → kept (checked in app/files/MainWindowFiles.cpp: `colors` only for URDF and 3MF).
- face appearances written over the body's colour; a STEP file of the component tree → kept.
- MitCad's STEP/IGES import reads the colour back (`Imported color <r> <g> <b>`) → kept.
- "3MF, USDZ, URDF and glTF colours, BRep files … and the files' shapes, names, units, schemas and assembly structure are unchanged" → kept as "3MF, USDZ, URDF and glTF colours follow their own rules, and BRep files hold no colours"; "unchanged" (shapes, names, units…) → dropped: history (a statement about the change).
- code and test → kept: Implementation subsection.

### Clone Body (3837)

- "GitHub mitcad/Mitcad#1330" → dropped.
- `clone_body` purpose (copy that does not move + Component from Bodies, one undo step) → kept: clone_body.
- examples: `clone_body` → kept: clone_body; `body_timeline` → kept: body_timeline.
- the command row → kept: clone_body; the query row → kept: body_timeline.
- both steps at the marker in the body's own component, naming, placement, design policy → kept.
- copy reads source as the timeline leaves it; rolled-back marker → kept.
- refusals with messages → kept.
- file stores the two steps; "nothing new is saved" → kept ("nothing else is saved").
- `body_timeline` lists … (classification, following into the new component, what each uses, source's and clone's lists, refused body, the timeline filter) → kept: body_timeline; `final_bodies.rs` → kept: Implementation of body_timeline.
- code and tests → kept: Implementation of clone_body and of body_timeline.

### Copy and Paste of bodies between designs (3995)

- "MitCad Cloud report: …" (the motivation) → dropped: history (why it was made).
- the `copy_bodies` row → kept: copy_bodies (as a `Query` table); the `paste_bodies` row → kept: paste_bodies.
- examples → kept, each in its entry.
- What Copy takes, design unchanged, refusals → kept: copy_bodies.
- Kept anywhere (clipboard, after the design changed or closed) → kept: copy_bodies.
- What Paste makes (base feature at marker in active component, no link, `source` label, coordinates, names `Screw (2)`, materials and appearances as a linked design's, one undo step, ordinary bodies) → kept: paste_bodies.
- Paste refusals → kept: paste_bodies.
- Insert as a Copy of chosen parts (`insert_component` `link: false` with `parts`; "it was refused before" → dropped: history), deletion of other occurrences, `remove_body` for root bodies, chosen parts keep their features, the ticked-differently refusal, a missing root body refused and taken back, `config`/`parameters` refused, the example → kept: A copy of chosen parts of a design.
- the application (Copy/Paste rows and view, Insert Component's Whole design / Choose parts…) → kept: paste_bodies and A copy of chosen parts of a design.
- code and tests → kept: Implementation of the body copy and paste; the copy-of-parts tests and `copy_parts.rs` → Implementation of the bodies' sources, names and links.

### A primitive on a face of another component's body (4233)

- `links` on primitives, what it reads, the example, follows the occurrence, fails without a link, copies/moves/Save as Component/Replace Component carry them, the `.f3d` import gives them → kept: box, cylinder, cone, sphere, torus (`links` bullet, example).
- test → kept: Implementation of the primitives.

### Points inside and boundary distances on bodies with display meshes (4276)

- same answers with or without display meshes; window meshes, CLI none; boxes from surfaces and curves, never display meshes; why a mesh box ends short → kept: Points inside and boundary distances on bodies with display meshes (internal: kernel behaviour).
- "Before this change, a point … 1 µm inside … had a boundary distance of 1 µm in the window and 0 in mitcad-cli" → dropped: history (the rule it fixed is kept).
- the features that use these calls → kept.
- "The segment crossings got the same change in mitcad#4263" → kept as "the segment crossings take their boxes the same way" (history framing and number dropped).
- other boxes of the analysis bridge → kept.
- tests → kept.

### Bodies that differ from their component (5017)

- the Make tab marks rows; `make_differences` query, example, `material` and `print` semantics, left-out bodies, `[]` → kept: Bodies that differ from their component.
- `core/model-api/src/body_notes.rs`, the test → kept: Implementation of the bodies' sources, names and links.
- ticket numbers (#1049, #1150) → dropped.

### Envelope (5043)

- purpose, add/edit/preview/undo/persistence, examples → kept: envelope.
- "This section is the default shape … [commands.md, Envelope: the Box shape]" → kept as the `shape` bullet with a link to Envelope's box shape.
- Source (`occurrence`, `bodies`, hidden count, linked components) → kept.
- `detail` → kept.
- How (tessellation within a quarter of the detail, grid of half the detail, marking, closing, flood fill, well-composed, runs of flat faces, faceted solid, `Kernel::boundary_body`, face names, square to axes, at most one cell outside, no kernel method of its own, `<feature>.b0` with a solid per piece) → client-visible parts kept in envelope (face names, square to axes, at most about half the detail size outside = one cell, one solid per piece, grid of half the detail); the algorithm's steps and kernel calls kept: Implementation of envelope.
- the new body (name, appearance hand-over, `"envelope": true`, `infos` text) → kept.
- follows its source → kept.
- refusals and failures (16 777 216 cells, 500 000 triangles) → kept.
- Linked components shown by their envelopes (5100): the `set_link_envelope` row; file re-read and wrap; base feature body `Envelope`; layout keeps no full geometry; `envelope: false`; each occurrence chooses (all the rules); undo step names; `link.envelope`, `link.frames`, `update_links`, `components` query `envelope`; the design file versions; joints with frames and the failure message; constraint rows; copies/moves/reparenting (`envelope_source`: Paste New, Move to… refusal message, Move Features into a Component); refusals; the application's three menu items and the Envelope command → kept: Linked components shown by their envelopes (level 4 under envelope, its own text starting with the `set_link_envelope` Command table; no feature example in it), except the copies/moves/reparenting bullet, which describes the `envelope` feature's `occurrence` and moved to envelope's own text, and the Envelope command, moved to envelope's own text. "The design file: … fields of this version; a build before it refuses" → kept as "a MitCad build that does not know `link.envelope` and `link.frames` refuses a design that has them" (version framing dropped).
- `max_triangles` for scripts → kept.
- tests → kept: Implementation of envelope.
- `joints::envelope_side`, `joints::remap_occurrences`, `app/browser/BrowserController.cpp`, `app/commands/EnvelopeCommands.cpp` → kept: Implementation of envelope.
- ticket numbers (#1271, #1276, #5019) → dropped.

### The last feature of each body (5397)

- `last_features` → `last_feature`, its meaning, no field when none, left out without the flag → kept: The last feature of each body.
- the application's use (timeline marks the feature; a face's creating feature) → kept.
- reads change heads only, results stay packed → kept.
- code and test → kept: Implementation subsection.
- ticket numbers (#1704, #858) → dropped.

### Fill Cavity (5417)

- examples, purpose (pocket or slit, where Replace Face says `the target splits the body`, thin walls), body keeps its id → kept: fill_cavity.
- `cap` kinds and side, `flip`, `offset` slot, `seed` → kept (as bullets).
- How it computes (four steps) → kept; the margin "grown by 1 mm (or 1 % of the body's size)" → kept as the code has it (1 % of the size, at least 1 mm; see contra-E.md).
- face names of the filled top, walls, pieces, coplanar names; preview's tool; recompute and undo → kept.
- the failure table → kept.
- error detail for agents; mesh body refused → kept.
- the application's command and link → kept.
- `docs/ui-conventions.md, "What a message says"` pointer → dropped: duplicate (the house rule for every message, not a fact of this feature).
- code and tests → kept: Implementation of fill_cavity.
- ticket number (#1818) → dropped.

### Weld (5788) with The `welds` query (5886) and Weld symbols from the model's welds (5917)

- purpose, kinds, bead → kept: weld.
- joint edges (0.01 mm), `edges` or found at the weld's point of the timeline → kept.
- `links` for other components' parts; bead in the weld's component → kept.
- the application's command and the Welds list → kept.
- examples → kept.
- `d1`, `d2`, lengths in mm, angle in radians (`"60 deg"`) → kept.
- the kind table → kept (the defaults of `angle`, `root_gap` and the spot `pitch` also given in the field bullets).
- intermittent, `side`, `bead` (with `feature_curves`, drawing views link), `process` → kept as field bullets.
- straight/round/other-curve sections; parts not modified but by a solid groove; result keeps runs, `feature_inputs`, welds not in the result store → kept.
- face names → kept.
- refusals with messages → kept.
- The `welds` query: example, row fields, `parts_list` and `build_cut_list` with `"welds": true` → kept: welds (its own entry under Queries).
- Weld symbols from the model's welds (`propose_drawing_welds` `from_model`) → kept: Weld symbols from the model's welds; "removes those of welds no longer built or no longer in the design" → kept as "welds that are not built or not in the design".
- code and tests → kept: Implementation of weld.
- ticket numbers (#2644, #2745) → dropped.

### Split for the print bed (5950)

- `split_for_bed` cuts a too-large body into pieces with connectors, the doc link, laid on the bed by its print orientation, a body without one as it lies (−Z down) → kept: handoff-E.md item 1 (`### Split for the print bed` under D's `## Splits`).
- ticket numbers (#2691, #2942) → dropped.

### A copy brings its library sources (5971)

- the rule (same record/design/build reused, else the next free id `S2`), undo → kept: A copy brings its library sources.
- "Before, the sources stayed behind: the copied derived parts failed with `library source S1 is not in the design` and the design … could not be opened again" → dropped: history (kept as the present outcome "the copied derived parts find their source, and the saved design opens again").
- code and tests → kept: Implementation of the bodies' sources, names and links.

## Other topics' fragments of group E's names (owners.tsv)

All of them were read; none describes one of group E's names beyond what its entry
holds, so none moved:

- base: import-export ("Mesh bodies in surface operations", "Design files of other formats as components", "The import's outcomes on the timeline"), assemblies ("Components and occurrences", "Find Repeated Parts"), linked-designs (several), documents, core, drawing-views, drawing-annotations, sketch-geometry, sketch-constraints, sketch-3d, build, parameters, printing: left (the word "base" in other senses: a base view, the `base` folder field, a base feature named while describing an import or a command; the base feature's own fields stay here).
- box: import-export (.rvt, glTF imports), build, drawing-annotations, drawing-views, linked-designs, manufacturing, app-and-agents, holes-machine-elements ("The `at` placement" example, "Gear Drive …"): left (passing mentions; "The `at` placement" is that topic's shared placement, linked from the primitives' `at` bullet).
- cylinder, cone, sphere: core ("Faces and edges with geometry": surface types), sketch-geometry ("Sketches on cylindrical and conical faces"), import-export ("Fit Surface"), holes-machine-elements ("The `at` placement", "Gear Drive …"): left (surface type names, not the feature types).
- torus: construction-measure ("Measure: a toroidal face's ring"): left (a face type).
- envelope: linked-designs (skeleton links, "A whole design linked with its components"), build ("Queries": a junction's `envelope`): left (the link mode `set_link_envelope` or another field named envelope).
- weld: drawing-annotations ("Weld symbols on drawing views"): left (the drawing annotation type `weld`; the model welds' symbols are in this file's Weld symbols from the model's welds).
- bounding_solid, fill_cavity, clone_body, paste_bodies, copy_bodies, body_timeline, welds: no other-topic fragments.
