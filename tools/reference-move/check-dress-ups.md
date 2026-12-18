<!-- SPDX-License-Identifier: MIT -->
# Completeness check: the dress-ups topic (mitcad#5300)

The topic file `core/model-api/src/reference/dress-ups.md` rewritten into
one entry per name it owns (`owners.tsv`: the feature types `fillet`,
`chamfer`, `sheet_corner_round`), current behaviour only. For each old
fragment: where its facts are now, and what was dropped as history (old
behaviour, how a fix was found, timings of the old code, version numbers,
ticket, report and GitHub numbers). Every other fact of the fragment is in
the new text; numbers, messages, field names, code and test names were
carried over word for word.

Dev's edits to the topic after the split (the short edge beside the
selection, and the letter's rounding that OCCT port patch 4141 may build)
are carried into the entries: Selected edges shorter than 0.001, The
kernel's second tries, A rounding with an edge far off its faces refused,
A refused rounding ends the operation at once.

## The new structure

- `### fillet`, `### chamfer`, `### sheet_corner_round` under `## Feature
  definitions`: each entry's definition, fields and own behaviour, its
  subsections (`####`) the cases only that feature has.
- `### What roundings and bevels share`: the rules of both dressups (chains,
  ends, the ways round a failure, refusals), linked from both entries.
- `## Tangent chains` (the `tangent_chains` query, owned by `core`),
  `## Radius dimensions of a fillet seen from the side` (drawing
  dimensions), `## Draft refusals past features at the drafted faces' edge`
  (owned by `face-features`): fragments of other topics' names that lived in
  this file, kept here cleaned so that their owners can take them.

## Old fragments of this file

| Old section | Now | Dropped as history |
|---|---|---|
| `### fillet` (the definition) | `### fillet`; its general bullets on chains, ends and failures in the shared section: tangent_chain → Tangent chains of the dressups; without tangent_chain → The selected edges alone; second tries (107) → The kernel's second tries; rings → Rings; edge overflow (121) → Edge overflow; narrow face path (1819, 2208, 2419, 2352, 2330, 2699, 2276, 3595) → Narrow faces taken away; 1926 → Narrow faces across the face; 2229/2329 → Past the flat faces at an edge's ends; 1821 → Pieces left of a face; 1253/1260/1458/2943 → Checks of the result; 1482/2038 → A face the roundings of two of its edges reach across; 2161, 2165, 235, 0260, 2365, 2228, 2582/2666, 2154, 1954/2068/4129, 2300 stay in the fillet entry | ticket numbers; rings' old warning ("the fillet is built as a ring about its circle …", until 1327); 2365's old walk and its asymmetric result; 2228 "the walk stopped at the first cusp"; 2582's old outcome (cap kept, no solid, 0.1 % smaller with a warning) and 2666's; 2419 "Before, this failed with …"; 2352's old 4 mm/2 mm outcomes; "which 0.71.0 refused at that corner"; 2330 "which the other fillet order did not have", "before, that material stood out … as a lip"; 2699's old error words; 2229/2329 old outcomes (failed or 0.1 % smaller with slivers, the kernel taking the same crossing twice); "The allowance was 1 % before 1327" (the example kept as a present fact); the two "That had warned `The fillet hangs …`"; "as quickly as before (bundle-dev-526)"; "GitHub #1216's 6 mm rounding after its chamfer read both" |
| `### chamfer` (the definition) | `### chamfer`; 1232/1238/1849/1612/1819 → Edge overflow and Narrow faces taken away; 2229 chamfer → Past the flat faces at an edge's ends; chain ends against a plane → Narrow faces taken away; 1260/1613 → the chamfer entry's concave bullet; 1185/1612 → the chamfer entry's failure bullet, with the 3385 words | "on GitHub #375's second design … stood out past that face … and above 5 failed"; "the kernel took each end's cut of a ball the long way round" (the present trimming rule kept) |
| A tangent fillet set's tangency weight (4862) | fillet › Tangency weight of a tangent set | "as before" |
| Weighted tangent roundings that meet one another (4894) | fillet › Weighted tangent roundings that meet one another | — |
| Weighted tangent roundings by the rolling ball's ways (5074) | fillet › The passes of a weighted fillet | "five times over as the import retried it", "the design took 101 s against 31 s" (the 2 s / 12 s comparison kept as the reason) |
| Chamfer: the other corner types built for the error only where they can differ (4875) | chamfer › The other corner types in a refusal's words | "no longer built", "as before" |
| Weighted roundings re-cut from a rolling ball with walked faces (5133) | fillet › The passes of a weighted fillet, pass 2 | "Since 4927 …" (kept as the present rule), "which failed on dev since 4927" |
| Fillet and Chamfer across a jog where a chain breaks (5169) | shared › Across a jog where a chain breaks; fillet's 2228 bullet links its "Too tight" | "at every radius" (the old failure) |
| Weighted tangent roundings of the valleys where tubes meet (5074) | fillet › Weighted tangent roundings of the valleys where tubes meet | the story of the trace runs: "the first bundle check ended it with the chamfer's error after 95 s", "the next check's trace showed …", "Before, the first pass failed at the node … over 75 s", the item's trace of the kernel's four edges ("the roundings intersect each other"); the fixes they led to (chain_owner, edge tolerances, curves stored on planes) are kept as rules |
| A fillet's ball rolling past a narrow strip onto a face further on (3106) | fillet › The ball rolling past a narrow strip onto a face further on | "Before, the strip's plane was continued …" (kept as the alternative shape); "an imported design's item fell back" |
| A chamfer running into a boss or pin standing in its band (3164) | chamfer › A bevel running into a boss or pin standing in its band; what counts → shared › Material standing in the band | "failed after about 40 seconds over a 1.2 µm piece of the top's edge" |
| Chamfers and roundings reaching a boss: curved faces, rounded feet (3267) | shared › Material standing in the band | "is wider now", "no longer taken", "go the ways they went before", "The cases of 3164 are unchanged" |
| A rounding with an edge far off its faces refused (3066) | shared › same title | "the preview waited 78 s for a Cancel" (kept: the meshing does not end) |
| Fillet and Chamfer on sheet corners away from bends (3456) | shared › Sheet corners away from bends; the corner beside a bend's warning text added from sheet-metal | "now also", "go on as before" |
| A refused rounding ends the operation at once (3479) | shared › same title; its UI test `ui-fillet-preview-cancel` also listed under fillet › A cancel stops a fillet | — |
| Chamfer and Draft refusals that say what stopped them (3385) | Chamfer bullet → the chamfer entry's failure bullet; Draft bullet → `## Draft refusals past features at the drafted faces' edge` | "Two refusals that guessed … now say"; "The chamfer's other refusals … are as before"; "were refused with the two old texts" |
| The natural law of a variable fillet (3687) | fillet › The natural law of a variable radius | "(as before; designs saved before keep their shape)"; "so the fillet fell back to the stored bodies"; "now, no longer as" |
| Convex and concave dressups meeting in a sharp corner of a face (3385) | shared › Convex and concave dressups meeting in a sharp corner | "was refused in the geometry kernel's corner words" (the words kept as the kernel's), "nothing that built before changes", "as before" |
| Fillet and Chamfer on a sheet rim ending at a bend line (3743) | shared › A sheet rim ending at a bend line | "Before this it was refused with …" |
| Narrow-face and cusp refusals of Fillet in its own words (3776) | corner words → shared › Narrow faces taken away (the words bullet); the rest → shared › Convex and concave dressups meeting in a sharp corner | "used to go on with `… bevels …` in a Fillet"; "Before, a narrow face's words replaced it" (kept as the reason); "Before, it was the one refusal … with nothing to point at"; the report number |
| A chamfer without a tangent chain ending at its edges beside a rounded rim (3780) | chamfer › A chamfer without a tangent chain ending beside a rounded rim; shared › The selected edges alone | "now", "since 2972", "as before" |
| A cancel stops the wedge's second fillet wherever it is (3813) | fillet › A cancel stops a fillet wherever it is | "The rest of 3708 (… did not return on 0.82.0)" |
| A variable fillet that tapers to zero at its ends (3798) | fillet › A variable radius that tapers to zero at its ends | the report number |
| A variable fillet's zero end without a start vertex (3850) | the same subsection | "Before, such a set was refused"; "had a straight piece of 0.0177 mm … the rounding failed on" (kept as the reason the test checks) |
| An open fillet or chamfer refused as the cusp where its dressups meet (3817) | shared › Convex and concave dressups meeting in a sharp corner | "as before (3776)" |
| A chamfer past a notch's short side to the bevel of the notch's back (3781) | chamfer › A bevel past a notch's short side to the bevel of the notch's back | "The geometry kernel cut the side outside its own length … was refused"; "was still refused: … 0.0085 off the notch wall's plane" |
| Setback distances per corner of a Fillet and a Chamfer (3952) | shared › Setback distances per corner | "(the `body` since 4000)"; "what the feature built before the field existed" (now: without the field) |
| A chamfer whose bevel consumes a short edge between converging edges (3939) | chamfer › A short edge between converging edges consumed by the bevels | "Before, the geometry kernel failed at the short edge's second corner" (the 1-long 60° tip kept as a case that builds); its "Still refused" (see the contradictions) |
| A rounding past a wall that closes onto a corner rounding (3936) | fillet › same title | "was walked onto the corner … was refused" (kept as the reason) |
| A rounding's end on smoothly joined swept faces (3711) | shared › Ends on smoothly joined swept faces; the concave-edge check rule → shared › Checks of the result | "Before, the geometry kernel grew …" (kept as the reason, without "dark marks" and the 0.69 mm tolerance); "Both had built right but ended with a warning … which was false" |
| A rounding rolled over a rounded foot in its band (3944) | fillet › same title | "Since 3267 the fillet was refused … before it, the kernel built it" |
| A rounding over ribs that run on into the body (3959) | fillet › same title | "No region was taken, and the fillet was refused"; "Two more things stood in the way … fixed with it" (both rules kept); "four of the six patterned ribs' parts" (kept as the 2e-8 case) |
| A chamfer whose consumed short edge lies beside a bevel starting off the face (3965) | chamfer › A short edge between converging edges …, first bullet | "Before, the geometry kernel cut that bevel by the faces beyond … was refused" (kept as the rule that it does not) |
| G2 fillet cross-section of two quartic spans (3878) | fillet › The two-span G2 cross-section (the rule from the fillet definition's `section` bullet moved here) | "so designs saved before read alike" |
| Fillet and Chamfer of a curved edge ending on a lower rim (3941) | shared › A curved edge ending on a lower rim | "The panel reported that …"; "Before, that cylinder could go round the other way" (kept as the reason); "Nothing else changes" |
| A chamfer whose consumed short edge's bevel meets a neighbour's only outside the face (3983) | chamfer › A short edge between converging edges …, second and third bullets | "Before, the geometry kernel found no point …" |
| Strips beside a torus through its axis stay (3973) | shared › Strips beside a torus through its axis | "(before, handed to the defeaturing, it did not end)" (the present reason kept) |
| Chamfer's vertex form (3943) | chamfer › The vertex form | — |
| Vertex chamfers among a pattern's features (4022) | chamfer › Vertex chamfers among a pattern's features | "Before, a pattern dropped it without a word." |
| A chamfer ending where the face beside its edge narrows to nothing (4087) | chamfer › A chain ending where the face beside its edge narrows to nothing | the report number; "Tangent Chain off took no other way, because …"; "The refusal also named the smooth joint … as 'its corner with the bevel of 1 more edge'" (the present rule kept) |
| Setback Corners refused by the geometry with nothing changed (4000) | shared › Setbacks refused by the geometry with nothing changed; its "Several bodies" bullet → Setback distances per corner, the panel's distances | — |
| A chamfer of one of two tangent edges along a vanishing face (4156) | chamfer › A chain ending …, "One of the two edges" | "Both were refused with …"; "Before, such a piece failed the join"; "With both edges selected nothing changes" |
| Fillet and Chamfer of the arc between stacked offset cylinders at every size (4108) | shared › A curved edge ending on a lower rim (the one-piece rule, the cases, the tests) | "On 0.85.0, most sizes failed …"; the old tries of the second body (1.5-times boxes giving an invalid face, the route giving up on two pieces); "That left the input's lower side face without volume" |
| A small chamfer along edges that are not smooth enough (4140) | chamfer › same title | the first version (3916) taken out again (its failing case kept as a case that builds) |
| A rounding whose contact leaves its wall before the end is cut by the bottom (4265) | fillet › A rounding whose contact leaves its wall before the end | "Before, only the last piece was cut … 0.22 and 0.44 mm … 0.29 mm below" |
| A fillet carried on past its ends along the face it runs along (4266) | fillet › A rounding carried on past its ends … | "GitHub #722's" (now "a reported block") |
| A rounding rolled on past convex edges at the chain's end (4314) | fillet › same title | "(4304's Fillet44)" |
| A rounding along an edge 0.00001 long (4371) | fillet › Selected edges shorter than 0.001 | — |
| A fillet ending where an earlier rounding rolled on past its end (4353) | fillet › A rounding ending where an earlier rounding rolled on past its end; the fading crease → shared › Tangent chains of the dressups and `## Tangent chains` | "4304's Fillet45 … fell back to the stored body"; "the chain took that crease on … failed in every way" |
| A bevel across a whole strip above a rim (4420) | chamfer › same title | "the check refused the bevel when the eight edges were listed … read the bevel's edges from the history state"; "The body itself is not yet right … 4440" (settled, see the contradictions) |
| A bevel reaching exactly to a rim below a strip (4440) | chamfer › A bevel across a whole strip above a rim | "The rim was put back cut by the plane …" (kept as what the rule avoids) |
| A fillet on a side cut along its seam (4417) | shared › A side cut along its seam; the invalid-shape words → shared › Checks of the result | "Before, it failed at every radius …"; "the reporter's second complaint: Shell failed on every face"; "the geometry kernel's wall failed there" |
| Vertex tolerances as wide as a face of a tiny rounding or bevel (4463) | shared › Vertex tolerances as wide as a face of a tiny dressup | "(as before 3780)" twice; the old file named for the 1 mm repair (`commands-2.md`) |
| A rounding's short edge: the fillet's own, not one point (4507) | fillet › Selected edges shorter than 0.001 | the tries that were not enough ("Checked in each try's own body …", the "other route"); "as before 4371" |
| A chamfer wider than a rounded corner on its chain (4563) | chamfer › A bevel wider than a rounded corner on its chain | "(kept before, at most with the warning of 1253)" |
| Tangent chains | `## Tangent chains` (fading crease added from 4353) | — |
| A radius on a fillet seen from the side (1694) | `## Radius dimensions of a fillet seen from the side` | "(1770, replacing the first fix of 1694, whose arrow pointed out …)"; "still" |
| Fillets and chamfers of edges with a corner inside them (2736) | shared › Edges with a corner inside them | "so that what was built before is built still" |
| Rounding ends past a narrow face (2713) | fillet › A rounding's end taking a narrow face away | "The geometry kernel gave an invalid solid there"; "ran out of its time" |

## Fragments in other topics' files

| Topic, section | Done |
|---|---|
| build, A slot's floor rounded past a wall low over a stretch (2697) | Moved whole to fillet › A slot's floor rounded past a wall low over a stretch; build keeps its heading and a link (its heading is the build topic's). Dropped: "(GitHub #799)", "is now parted", "the cases before … as before", the old step's 0.084/0.305 mm widths. |
| sheet-metal, Diagonal corners, corner rounds at an arc, … (3520) | The `sheet_corner_round` paragraph moved to `### sheet_corner_round`; a link left. Dropped: "as before", "still". |
| sheet-metal, Folded sheet features | "`sheet_corner_round` uses the same corners and `radius`" now links to the entry; the corner rules there are shared with `sheet_corner_chamfer` (owned by sheet-metal) and stay; the entry links to them and repeats only the round's own rules (the arc, a whole side tangent to an arc beyond). |
| sheet-metal, Sheet rules and base Face | The link to the sheet-corners section points at the new anchor; its corner-beside-a-bend paragraph describes `sheet_reference` and the sheet's developed form and stays; its warning text is quoted in Sheet corners away from bends. |
| sheet-metal, The edges of stored corners (1766) | The `sheet_corner_edges` query (sheet-metal's); mentioned from the entry. |
| solid-features, Fillets and chamfers among the features | A pattern's behaviour (its copies, names, order); stays, linked from the topic's intro and the vertex-form pattern section. |
| solid-features, Weld; drawing-annotations, Weld symbols on drawing views; holes-machine-elements, thread, Thread depth and fade, boss; face-features, Shell whose wall follows a modelled thread; build, End caps; manufacturing, CAM sections; import-export, Mesh bodies in surface operations; sketch-geometry, The work steps of a sketch; core, Several features in one preview | Mentions: they describe their own features (a weld's fillet type, a thread's or boss's own chamfer and fillet options, CAM chamfer passes, mesh bodies refused by surface operations, a preview of several features), not the `fillet` or `chamfer` feature. Left as they are. |
| sketch-projections, A curve touching another tangentially at a shared end (3888) | Its link into this file points at the new anchor. |
| app/COMMANDS.md | Its link to the vertex form and its three quoted section names follow the new headings. |

## Contradictions decided by the code

| Name | Fragments | What the code does |
|---|---|---|
| `fillet`, `variable` `law: level` | The definition: "OCCT's smooth interpolation of all the radii, level at both ends"; 3687: "MitCad's smooth law … level at both ends" | The law the kernel interpolates (`geometry/src/dressup.cpp:2536`: "the interpolation OCCT makes of the radii along a spine (ChFiDS_FilSpine with Law_Interpol)"; `core/model/src/features/fillet.rs:50` `VariableLaw::Level`). Written: the smooth law the geometry kernel interpolates, level at both ends. |
| `chamfer`, short edge between converging edges | 3939: "Still refused: … an asymmetric tip chamfered half again as wide as it is long"; 3965: that case builds, "Still refused: … wider still (4 and more across)"; 3983: 4 and 6 build | Port patches 3965 and 3983 (`third_party/vcpkg-ports/opencascade/3965-…`, `3983-…`; `geometry.port.3965`, `geometry.port.3983`) build both; only the curved case is refused (3983's). Written so. |
| `chamfer`, a rim beyond a strip | 4420: "the way past narrow faces builds it with a triangle of the rim cut away along one of its four sides"; 4440: every side kept | `put_walls_back` and `foot_width` (`geometry/src/cutouts.cpp:2846`, `:2893`, `:2975`) keep a wall part met only along the far edge; `cli.chamfer_rim_as_high_as_bevel`. Written: the whole rim kept. |
| `fillet`, weighted valleys through tube nodes | 5074 (valleys): "Open: the weighted case of the test does not build yet", then fixes found from its traces | `geometry/tests/bundled/test_fillet_tube_node.cmake:7-11` still runs the test traced "while the weighted case is open". Written: open, with the rules of the fixes. |
| `tangent_chains` (the query's chain) and the dressups' chain | Tangent chains: stops where edges turn and where concave meets convex; 4353: the dressups' and the query's chains do not turn through a fading crease | `EdgeContinuations::across_fading_crease` (`geometry/src/face_select.cpp`), used by both. Written into both. |
| `fillet`, the tighter try for a short edge | 4507 (selected edges shorter than 0.001): "an edge only a tangent chain takes on, a short edge beside the selected ones … does not bring the tighter try in"; 4855 (dev, after the split): such an edge, not selected, meeting a selected edge at a vertex, brings it in | `short_edge_beside` and `t_short_beside` (`geometry/src/dressup.cpp:7156`, `:7315`, `:14264`): an unselected edge under 0.001, not one point, meeting the selection at a vertex takes the tighter try. Written as counting. |
