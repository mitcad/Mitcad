<!-- SPDX-License-Identifier: MIT -->
# Completeness check: face-features

The phase B rewrite of `core/model-api/src/reference/face-features.md`
(mitcad#5384, part of mitcad#5290). For each old fragment of this topic's
names: where its facts are now, and what was dropped as history. The old
text is `git show d591e98b93:core/model-api/src/reference/face-features.md`
(the verbatim move) and the other topic files at the same commit.

## The names and their entries

`tools/reference-move/owners.tsv` gives this topic ten names. Each has one
main entry under `## Feature definitions`:

| Name | Kind | Entry (heading) |
|---|---|---|
| `shell` | feature | `### shell` and its `####` subsections |
| `draft` | feature | `### draft` and its `####` subsections |
| `offset_face` | feature | `### offset_face` |
| `move_face` | feature | `### move_face` and its `####` subsections |
| `press_pull` | feature | `### press_pull and face_run` |
| `face_run` | query | `#### The `face_run` query` (a `Query` table row, so `model_reference {"query": "face_run"}` finds its row) |
| `delete_face` | feature | `### delete_face` |
| `replace_face` | feature | `### replace_face` |
| `split_body` | feature | `### split_body` and its `####` subsections |
| `split_face` | feature | `### split_face` |

`### Face features in common` holds what the features share (references,
`offset`, `direction`, mesh bodies, the split at creases). Each entry ends
with a `<!-- mcp: internal -->` section, "<Name>: code and tests", that
holds the code, test, trace and kernel-patch pointers of the old fragments.

The file has no ticket number in a heading or the text (patches are named by
what they do, their files by a glob; test and file names that contain a
number are paths) and no history wording ("now", "no longer", "since",
"before" in the sense of an earlier version, "used to").

What was dropped in every fragment, not repeated below: ticket and GitHub
issue numbers, report numbers and reporter's wording; "Follow-up of …";
"Before, … failed with …" and "now builds" (the failure that was fixed); the
lab's tracing narrative of a cause (which kernel step took which branch);
OCCT port patch numbers (the patches stay under
`third_party/vcpkg-ports/opencascade/`); "unchanged" lists of what a change
did not touch; stress-run timings and the stress corpus's item lists; and a
test's exact measured volumes (the tests keep them).

## Old fragments of this file

| Old heading | Now in | Dropped as history |
|---|---|---|
| Face features: shell, draft, offset_face, delete_face, replace_face, split_body, split_face | the common part: Face features in common; shell paragraph: shell (fields, names, Tangent Chain refusals), Shell: how the wall is built (kernel wall, healing of 1 µm gaps, cavity), Shell: parts left solid and the warnings (thin parts, plates, curved parts, roots, roundings taken away, warnings and their format), Shell: refusals (corner refusal, nothing can be hollowed, fading creases, join failure, exact-thickness rounding, unclosable wall), Shell: shapes and limits (vanishing faces, split creases, lofts, Y tube, equal pipes Sharp and Rounded, placed bodies), Shell: code and tests (`MITCAD_TEST_OCCT_REFUSES`); draft paragraph: draft (fields, names, the sketch on a drafted slot floor following it), Draft about a fixed plane; offset paragraph: offset_face (fields, carry_tangent, steps, planar faces, whole faces, refusals, C0 faces, built cases and the rib-at-seam limit), Offset Face: code and tests (traces, tests); delete: delete_face; replace: replace_face; split: split_body, Split Body: keeping only some pieces, tools of other components, split_face | "which before came back as the body itself"; "before, Sharp failed with `the offset faces do not close up`"; GitHub #641/#645/#829 shape descriptions reduced to the shape kinds; volumes of the equal pipes (22.95 mm³); "(since mitcad#4307 without 'at this thickness')"; reported 0.72.0 crash on Windows; the reported body's volume 23801.198 mm³; "inward was right before"; "Linux said 'the offset produced no solid'"; "Before, the reported shelled body's ceiling … `NCollection_DataMap::Find`"; "mitcad#2438; default false, so offsets stored before it keep their faces" reduced to the default |
| Shell: faces with their own thickness | Shell: faces with their own thickness | "(mitcad#2698, before against the largest inside thickness)" |
| Shell: a face's own wall exactly as thick as the body is deep | Shell: faces with their own thickness (A wall as deep as the body), Shell: code and tests | "before, the shell failed with 'the shell produced an invalid shape' while 7.99 built"; the old note "measured against its own 2 mm" |
| Keeping only some pieces (`keep`) | Split Body: keeping only some pieces | none |
| Draft from a parting line | Draft from a parting line, Draft: code and tests; the copies' sentence in draft (Copies) | none |
| Shell: the refusal says what stopped the cavity … | Shell: refusals (the refusal for parts left solid, what the cavity records), Shell: code and tests (`cavity_stop`, the probe, `MITCAD_SHELL_DUMP`, `-DMITCAD_SHELL_CAVITY_PROBE`) | the stress corpus's five items and where each stopped; "the other four are not built yet" (built since: see 4820) |
| Shell following a thread on a body wider than the thread | Shell: modelled threads (the void holds the plain void past the thread's radius) | the stress item's numbers (9314.6 mm³ instead of about 650) |
| Shell: a hole closed by a small part's foot is filled … | Shell: how the wall is built (step 2: a cut that meets a thin part only along its own floor is filled) | the four stress items and which three it covers |
| Draft from a parting line: both sides, Tangent Chain with faces, the import's pull | Draft from a parting line (both sides, why one feature, Tangent Chain with faces, the `.f3d` import) | the Draft command's controls (Draft Sides, Angle 2, Other Side, Pull Direction's tooltip): the application's, in app/COMMANDS.md (Draft) already; "it wrote `symmetric` beside it, which the model refuses" |
| Shell, Rounded: a boss narrower than twice the wall near a rim | Shell: parts left solid and the warnings (facing flat faces go with the part), Shell: shapes and limits (half a torus with bosses; the arc-join limit for bosses narrower than the wall), Shell: code and tests (crash handlers) | the two bodies' sizes and volumes; "the exact cavity … dips a little over each boss" (a measurement note) |
| Shell: a test runs the refusal for the small parts left solid | Shell: refusals (when the refusal is given), Shell: code and tests (`MITCAD_TEST_OCCT_CRASH`, `geometry.shell_left_solid_refusal`) | "had no test: every stress item that reached it now builds"; the reasoning why the refusal stays |
| Shell, Rounded, of a notched prism with a side of extrusion | Shell: shapes and limits | how the kernel failed before the patch |
| Shell where an edge turns back | Shell: how the wall is built (step 7), Shell: refusals (the turned-back edge's words) | the ball-with-pad numbers (in the test) |
| Shell: bodies with a slit hole, moved after the shell | Shell: shapes and limits, Shell: code and tests (the tests; turned and moved bodies keep their volume) | the stale reference to "commands-3.md" |
| Shell: sharp walls where four planar faces meet at a corner | Shell: how the wall is built (step 5, planar bodies only, after the other steps), Shell: refusals (planar corners never refused) | GitHub #974's description; "(mitcad#2952: first tried on every failed offset, it gave a block with a thin fin split side faces …)" |
| Draft: free-form sides, roundings in the chain, cut-outs it runs into and apexes | Draft about a fixed plane (what it tilts, the tangent chain, the apex refusal), Draft: features, roundings and hollows in the way (cut-outs) | "Before, such a face was refused"; "the kernel took the radius's size past the apex and the draft built an hourglass" |
| Draft: features near the drafted faces, roundings in pieces | Draft: features, roundings and hollows in the way; Draft about a fixed plane (a rounding's sides counted) ; Draft: code and tests (`MITCAD_DRAFT_TRACE`) | "it crashed where a boss's side crossed the rim"; "Before, an edge split there … made the rounding 'no rounding of one radius'" |
| Draft: closed hollows, features at a seam, features over a rounded rim | Draft: features, roundings and hollows in the way (hollows, features over a rim's seam, the order the body was made in) | the plain body's tolerance 0.23 and how the kernel merged on a wrong circle |
| Draft: a rim left in pieces by a feature taken away | Draft: features, roundings and hollows in the way (the pieces joined) | the "Not solved here" paragraph: solved by the later fragments (3459, 3614) |
| Move Face and Offset Face through the regions the faces enclose | Move Face through the regions the faces enclose; offset_face (last way) | "used to move the hole whole, flat and all"; the reported bracket's description (its test stays) |
| Draft: free-form rims, roundings across the drafted seam, a notch in a rounding's way | Draft about a fixed plane (exact sections, periodic drafted side), Draft: features, roundings and hollows in the way (vertex stays on the rim, the notch taken away from the plate without its rounding, a rounding in two faces made again at once, pads over the drafted rounding refused) | "left it by 1.7 mm"; "2300 mm from its place"; "ran for minutes … a stress run took it for a hang"; the "Not solved: the design's radius" item (solved, 3614) |
| Draft about a sloped plane: sides extruded off the pull direction | Draft about a fixed plane (cylinders and sides within 45 degrees, the tangent chain, the refusals before the kernel, the kernel's own refusal) | "Before, a cylinder was drafted only about an axis along the pull direction"; the "Unchanged" paragraph |
| Shell of a body whose last changes are modelled threads | Shell: modelled threads | the cost figures (half a second per turn, 16 000 faces); "(since mitcad#3733 only where …)" folded into the rule |
| A draft past a feature edge along the drafted face's seam | Draft: features, roundings and hollows in the way (the seam refusal) | how the kernel failed |
| Thicken hides its surfaces | moved verbatim to sweeps-surfaces.md (thicken is that topic's name); the thicken entry's link points to it there | none |
| Shell whose wall follows a modelled thread | Shell: modelled threads (when it follows, the void's construction, names, refusals), Shell: code and tests | none |
| A draft past a hole beside a spline side's closing point | Draft about a fixed plane (a closed edge keeps its whole turn, the seam within tolerance) | the 0.2 and 0.05 micrometre narrative |
| Delete face closed over by the faces around | delete_face (Closed over), Delete Face: code and tests | cloud report #1384's wording |
| Shell: a wall that is the body down to an opening | Shell: parts left solid and the warnings (the faces not named, the 15 by 15 grid), Shell: faces with their own thickness | GitHub #974's warning text before ("does not fit under 8 faces"), GitHub #800 |
| Shell: a rounding that closes up, and creases split on surfaces only | Shell: parts left solid and the warnings (the closing note, the 7 by 7 grid), Face features in common (the split cuts surfaces only) | the cup's lab volumes and the old split's nine pieces |
| Shell of threaded bodies: the stress shapes, undercuts and long threads | Shell: how the wall is built (cuts more than a quarter round, exact fill), Shell: modelled threads (the closed hole's void, undercuts, the 1000-face refusal) | the stress rerun's timings |
| Shell whose wall follows a thread over a part of its face | Shell: modelled threads | how the solid was clamped before |
| Shell of a notched prism …; a wall closed over an opening refused | Shell: how the wall is built (the closed-over refusal and its unchecked rim), Shell: shapes and limits | the kernel's earlier wall |
| Delete face of a wall of a closed channel | delete_face (A wall of a closed channel), Delete Face: code and tests | the reported design's face counts and volume difference |
| Shell of a sweep past a tight arc's axis | Shell: how the wall is built (spindle torus), Shell: shapes and limits (Rounded outside of that body not built) | the reported design's later features ("see the section on mitcad#4307") |
| Shell of a dome poking out through a slanted side | Shell: shapes and limits, Shell: refusals ("at this thickness" left out of the kernel's join failure), Shell: code and tests (the reach to Offset Face and Thicken) | the three kernel causes in detail; the lab volumes |
| Shell of a prism … notched through its whole height | Shell: shapes and limits | the kernel's failure before |
| Shell of a body kept inside a ball | Shell: how the wall is built (step 4) | the block and ball's measures (in the test) |
| Shell with a closed void of a flat plate notched on its top's edge | Shell: shapes and limits, Shell: code and tests (the arc dropped) | the foot-of-perpendicular narrative |
| Shell of a cylinder with a notch and a cross bore near its side | Shell: how the wall is built (step 2: floors go with their cut, ends moved out by the wall) | the body's sizes |
| Shell: a part whose inside wall does not meet the face it stands on left solid | Shell: parts left solid and the warnings (Sharp, parts at an edge) | the refusal it gave before |
| Shell of a body kept inside a ball: its notch, pads and bosses | Shell: how the wall is built (an invalid step counts as failed) | the four shapes' volumes |
| Shell: small parts on a plate bounded by a long spline left solid | Shell: parts left solid and the warnings (the measure of a removal) | the volumes of the example |
| Replace face carrying its tangent chain | replace_face (`carry_tangent`), Replace Face: code and tests | none |
| Draft of an extruded side stored as a B-spline surface | Draft about a fixed plane (B-spline extrusions, the refusal past 45 degrees) | "Before, such a side was refused" |
| Rounded Shell of a dome poking out through a slanted side | Shell: shapes and limits | "4 mm outside is still not done by the kernel" (built since: 4316, 4384) |
| Shell with a closed void of a notched spline plate drawn symmetric about the notch | Shell: shapes and limits, Shell: code and tests | none |
| Shell: a part at a corner whose inside walls have no corner to meet in left solid | Shell: parts left solid and the warnings (parts at a vertex, taken last), Shell: how the wall is built (step 6) | the boss's sizes |
| Shell, Rounded: what the geometry kernel cannot build fails in words | Shell: refusals (the two Rounded messages, with the code's own words) | "Before, the geometry kernel built a wall that was not a valid solid" |
| Rounded Shell outside along a concave edge that reaches the removed face | Shell: shapes and limits (L block, dome Rounded outside), Shell: how the wall is built (an edge's range past its curve refused in words, the end painted) | the kernel's loop sorting narrative; "the whole reported design still fails there" (built since: 4384) |
| Shell: slit holes at 1000 mm, a split on a hole's floor, holes near a spline side | Shell: how the wall is built (fuzzy value, faces on one plane made one, walls of a cut go with it) | none |
| Shell, Rounded: the wall ends at a round top crossed by a notch's back wall | Shell: shapes and limits, Shell: refusals (the message stays for a removed face that is not flat) | the expected volume |
| Shell: a part beside a face narrower than a thousandth of a millimetre left solid | Shell: parts left solid and the warnings (the kernel's local test), Shell: code and tests (the trace) | the 0.001 mm step it used before |
| Shell of a body with faces side by side on one plane | shell (names: the merged face carries both), Shell: how the wall is built (the merge before the closed offset) | the ball's numbers |
| Defeaturing and Draft of a body stored with every face as B-splines | delete_face (B-spline roundings), Draft about a fixed plane (such a body drafted), Delete Face: code and tests (`ClosingPoint`) | the intersection's wrong-end narrative |
| Shell, Rounded: holes narrower than the wall whose walls cross | Shell: how the wall is built (step 2, the outer half of the torus), Shell: shapes and limits | "Not changed by this" (solved by 4579) |
| Rounded Shell outside the whole mirrored reported design | Shell: shapes and limits | the extension narrative |
| Shell, Rounded: faces narrower than the wall beside a rounded join | Shell: shapes and limits, Shell: refusals (the faces still refused) | none |
| Draft of a swept body's ends | Draft: features, roundings and hollows in the way (the Two Sides refusal), Draft about a fixed plane (a flat face leaning past a free-form neighbour), Draft: code and tests (the volumes by MitCad's integration) | the BRepGProp area discrepancy (a measurement note of the kernel's integration) |
| Draft: a pull direction of its own, and fixed edges without a plane | Draft: the pull direction, Draft about fixed edges, Draft about a fixed plane (the two-sided refusal), Copies, Draft: code and tests | "so stored drafts read, write and rebuild unchanged" |
| Move face | move_face, Move Face: up to an object, Move Face: code and tests | the history of which way an edge used to run ("the edge where it was gave the way before") |
| Press Pull continued: `press_pull` and the `face_run` query | press_pull and face_run, The `face_run` query, Press Pull: code and tests | none |
| Move Face on the reported designs | Move Face: code and tests | none |
| Move Face and Offset Face of a rib's end into the wall it joins | move_face (across a step, a rib's end) | "where the region the end swept was removed whole before and took a slot out of them" |
| Delete face where the gap closes beyond the neighbours | delete_face (the second try), Delete Face: code and tests | "no longer has its seam … no longer joined" reworded as current rules |
| Drafts about fixed edges, holes that end on their object | Draft about fixed edges (the draft part); the hole part moved verbatim to holes-machine-elements.md, "Holes that end on their object" (hole is that topic's name) | none |
| Shell: a face's own wall through an opening | Shell: faces with their own thickness (A wall through an opening, the chamfered flange, the rounded edge not built) | "before, 'the shell produced an invalid shape' at 8"; "which since mitcad#3891 they are not" |

## Fragments in other topics' files

| File, section | What | Done |
|---|---|---|
| solid-features.md, The extended tool of a split or trim | the preview of the extended tool | merged into Split Body: the extended tool; the section's text replaced by a link |
| solid-features.md, Split Body's pieces by the sides of its plane | split_body's ids by side | merged into Split Body: piece ids by the sides of its plane; replaced by a link (the heading kept, so the link from "Body ids of a split's pieces" resolves) |
| solid-features.md, Extend Splitting Tool lengthens open sketch curves | split_body's and split_face's `extend` | merged into Split Body: the extended tool; replaced by a link |
| solid-features.md, Extrude: … and Replace Face onto a face of its own body | Replace Face onto a face of the same body | merged into replace_face; the paragraph replaced by a one-line link (the Code and Tests lines kept, they cover the extrusion too) |
| solid-features.md, Body ids of a split's pieces | ids of pieces of every splitting feature | left: a rule of many features; split_body links to it |
| solid-features.md, Assembly scope for Extrude Cut | names `split_body` among what names only what it uses | left (one clause); split_body says tools are references |
| solid-features.md, Fillets and chamfers among the features | a draft repeated by patterns and mirrors | left (the patterns' rule); draft links to it |
| solid-features.md, move, align, scale; Coordinate System to Coordinate System | the transform `move_face` shares with `move` | left (the transform's own entry); move_face links to move, align, scale |
| assemblies.md, Free Move by values | `free_values` of the transform | left (the transform's); listed in move_face's `transform` row |
| core.md, Preview | a `move_face` preview's `motion` | left (a list of what previews report); move_face says it and links to it |
| sketch-geometry.md, Offset Face lowering a face between walls | offset_face's region removed first | merged into offset_face (planar faces); replaced by a link |
| sketch-geometry.md, Offset Face past the edge of a narrowing face beside it | offset_face's region parts between levels, the second division, the shell of such a body | merged into offset_face, move_face (across a step) and Shell: parts left solid and the warnings; the traces into Offset Face: code and tests; replaced by a link. Dropped: the rounds' narrative ("Still open", "Round five", "The bundle check's trace showed …"), whose end state (the half ring builds, the test requires it) is kept |
| drawing-views.md, Draft: a time for taking features away | the 20 s limit on taking features away | merged into Draft: features, roundings and hollows in the way and Draft: code and tests; replaced by a link (the section had been placed in drawing-views by the move) |
| drawing-views.md, Draft: the design's rounding at a notch shorter than the radius | the kernel's rounding check under another rounding's ball; the rim-alone limit | merged into Draft: features … (Limits) and Draft: code and tests; replaced by a link |
| dress-ups.md, Chamfer and Draft refusals that say what stopped them | the Draft bullet's refusals | merged into Draft: features, roundings and hollows in the way; the bullet replaced by a link (the Chamfer bullet and the common Code and Tests stay) |
| dress-ups.md, A fillet on a side cut along its seam | Shell on the body cut along its seam | merged into Shell: how the wall is built (the seam turned away) and Shell: code and tests; the paragraph replaced by a link and the chamfer's sentence and tests, which stay there |
| build.md, BUILD: a part's automatic name | `face_run`'s `feature_end` of a BUILD part | left (the BUILD rule); its mention of the old heading "Press Pull continued" is a link to press_pull and face_run now; the face_run row links back |
| import-export.md, Mesh bodies in surface operations | mesh bodies refused by these features | left (a rule of many features); Face features in common links to it |
| import-export.md, Mesh tools … Offset and Shell | `mesh_offset`'s shell mode | not this topic's `shell` (the heading lists the word only) |
| sweeps-surfaces.md, Patch, Stitch and Thicken; trim_surface | a `delete_face` that leaves a gap open; `trim_surface`'s tool as `split_face`'s | left; trim_surface's link to the old "Face features" heading points to split_face. The `delete_face` "that leaves the gap open" is not settled: `delete_faces` (`geometry/src/faceops.cpp:7001`) always closes the gap or fails |
| sheet-metal.md, Punch; construction-measure.md, Draft analysis | the word `draft` as a punch field and an analysis type | not this topic's feature; draft links to Draft analysis |

## Contradictions and what the code does

| Name | Fragments | What the code does | Where |
|---|---|---|---|
| shell | first section: `rounded` "rounds the outer corners"; "Shell: faces with their own thickness": rounded along the edges where the offset pulls away (convex for the outside, concave for the inside) | the second: `rounded` selects the kernel's arc join (`GeomAbs_Arc`) instead of the intersection join, which rounds the offset where it pulls away from the body; written so | `geometry/src/faceops.cpp:3648` |
| shell | first section: thicknesses "at least one, not negative" | three refusals: neither given, a negative one, both zero | `core/model/src/features/shell.rs:156`, `:242`, `:245` |
| shell | "Shell of a dome …": refusals without "at this thickness"; the corner refusal quoted with "at this thickness" | the corner (edge) refusal keeps "at this thickness"; the kernel's join failure and "offset faces do not close up" have none | `geometry/src/faceops.cpp:3311`, `:378`, `:237` |
| shell | "Shell, Rounded: what the geometry kernel cannot build fails in words" quotes the two Rounded messages shorter | the messages end with "(the face's offset vanishes there)" and "(a cut across its rounded edge comes within the wall's thickness of it)"; written as the code has them | `geometry/src/faceops.cpp:225`–`230` |
| shell | "Rounded Shell of a dome …": Rounded 4 mm outside "still not done"; "Rounded Shell outside along a concave edge …": "the whole reported design still fails there"; "Rounded Shell outside the whole mirrored …": builds | builds: the whole design Rounded 4 mm outside is a case of `cli.shell_reported` that requires one valid body | `tools/cli/tests/shell_reported1496_whole.json` (the "Rounded, 4 mm Outside" case) |
| shell | "Shell of a sweep past a tight arc's axis": "Rounded outside of the wedged body below still fails" | not settled by a test: `geometry.shell_spindle_sweep` checks Sharp inside and outside and Rounded inside only; kept as a limit of that body alone (the whole design builds) | `geometry/tests/test_shell_spindle_sweep.cpp:206`–`209` |
| shell | "Shell of a body whose last changes are modelled threads": a wall no thicker than the thread's depth refused; "Shell whose wall follows a modelled thread": not refused where the wall can follow | refused only where the wall cannot follow (several threads, an opening, Rounded, an undercut, end chamfers, a tapped hole) | `core/model/src/features/shell.rs` (`ShellDef::following`, the refusal at `:397`) |
| draft | "Draft: free-form sides …": the refusal "names those sides too"; "Draft of an extruded side stored as a B-spline": quotes "only planar, cylindrical and conical faces … can be drafted" | "only planar, cylindrical and conical faces and sides extruded within 45 degrees of the pull direction can be drafted, and the fixed plane must cross them" | `geometry/src/faceops.cpp:4019` |
| draft | first section: "Without `tangent_chain`, a face tangent to a drafted one is unsupported"; "Draft about a sloped plane": "refused in words where a tangent face is not selected" | refused in words: "… is tangent to a drafted face; without a tangent chain only the selected faces would be drafted, but the geometry kernel always drafts the whole chain" | `geometry/src/faceops.cpp:4027` |
| draft | "Drafts about fixed edges": "Such a draft has one angle: not symmetric, no angle2, no offset"; first section: `angle2` with `symmetric`; "both sides": "`symmetric` with `angle2` is refused as before" | `symmetric` with `angle2` is refused for every draft ("a symmetric draft has one angle"); fixed edges with either or an offset: "a draft about fixed edges has one angle and takes no offset of its plane" | `core/model/src/features/draft.rs:251`, `:296`, `:307` |
| split_body | first section: with `more_tools` "one that reaches none fails" | the refusal says "splitting tool <k>: it divides nothing" (or the kernel's reason) | `core/model/src/features/split_body.rs:307` |
| split_body | "The extended tool of a split or trim": no preview "with a body or sketch curves as the tool"; "Extend Splitting Tool …": the preview shows sketch curves too | only a body tool has none; sketch curves are shown (swept, open ones lengthened) | `core/model/src/features/face_refs.rs` (`extended_tools`, the filter of `Resolved::Body` near `:691`) and `a_split_previews_its_extended_tool_past_the_bodies` |
| offset_face | `carry_tangent`: "A removal that deletes a face beside the roundings is refused (…): … the faces are then grown only to 0.9 of the length" | not a refusal: the faces are grown to 0.9 of the length that would close the smallest such rounding, so no face is deleted | `geometry/src/draft_rounds.cpp:87`–`92` (`kWrapShare`) |
| offset_face | first section: `tangent_chain` "default false, so offsets stored before it keep their faces" | default false, left out when false | `core/model/src/features/offset_face.rs:36`–`37` |

## Pins fixed

- `core/mcp/src/reference_tests.rs`, `a_section_by_its_heading_or_a_name_it_lists`:
  `{"section": "split_body"}` finds the entry `split_body` (an exact heading
  comes before a heading that lists the name); `{"section": "face_run"}`
  finds `press_pull and face_run`, a heading that lists it.
- `tools/reference-move/manifest.tsv`: a row (`-`, `hand`) for each new
  heading of face-features.md and for "Holes that end on their object";
  "Thicken hides its surfaces" is in sweeps-surfaces now. The old rows stay
  as the record of the old files' headings.
- `tools/reference-move/anchors.tsv`: each old heading of this topic points
  at the section that holds its facts (for links a branch made before the
  move still has); thicken's at sweeps-surfaces.
- `tools/reference-move/owners.tsv`: the rows of the moved thicken and hole
  fragments name their new files and headings.
- Links into face-features.md: app/COMMANDS.md, app/COMMANDS-2.md,
  core/import/docs/f3d-history.md, f3d-rounds-4.md, sweeps-surfaces.md; the
  cited headings in app/commands/FaceCommands.cpp, MoveCommands.cpp,
  SplitToolLinks.hpp, core/model-api/src/press_pull.rs and
  tools/cli/draft-swept-ends-reported-test.py.
- No `model_reference {"section": …}` string in `core/mcp/src/catalog.rs`
  or `core/mcp/src/schemas/` names a heading of this topic.
