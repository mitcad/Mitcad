# The .f3d import: the history as the reference

How the replay is checked against the ASM history in the file: the history
as the reference, the named inputs, sketch patterns, threads, sweeps, path
patterns and what the history settles. Part of the [.f3d import](f3d.md)
notes; the [import documents](../README.md#documents) list the other topics.

Tests named below that no longer run (taken out on 27.12.2026, their reasons
in that change's commit): `cli.f3d_compare_booleans_bodies`,
`cli.f3d_compare_booleans_probe`, `cli.f3d_full_round_strip`,
`cli.f3d_offset_pockets`, `cli.f3d_reported_spring_generator`, `cli.f3d_stored_profile_face`,
`cli.f3d_trace_cut_probe`,
`cli.f3d_frame_corner_roundings`.

## The history as the reference

`core/ffi` reads the ASM history of the `.smbh` blobs and rolls it back
operation by operation. A timeline item's `_f3d.result_no` is the number of
the ASM state its operation made. Each component's history counts its own
operations (two components both have an operation 3), so the number names
the operation of the blob of the component that owns the item
(`_f3d.component`, [*Components*](f3d-components.md#components)) when that blob has it; else (a feature
that changes another component's bodies) of the other blobs with that
number that no item of their own component names, those whose bodies it
changed first. A history blob belongs to the component whose items name
most of its operations (mitcad#156), where they name more of them than
another component's items do and more than of another blob; the other
blobs go by the bodies they share with a component's `.smb` blob (the
numbers count per component, so inserted parts, whose base features are
all their component's operation 3, name every such blob alike). (By the bodies
alone, a body moved into a new component, which is in that component's
`.smb` too, linked the root's history to the new component; then neither
history was its component's, every item of the design went into one
component, and the items of the other components missed their states.)
A component made from bodies has no result number of its own; its
operation is that of the base feature that put the bodies into the new
component's history (`_f3d.made_result_no`). The states of all blobs are
merged in timeline order into one sequence, oldest first:

- an operation no item names gives one state, before the blob's next named
  one;
- components inserted from other designs bring their own histories, which
  come last;
- without item numbers (external dumps) states are merged by their
  numbers;
- the last state is the stored design.

Matching rules:

- An item with a known state must give exactly that state (measures within
  1e-3). First the replay is brought to the state before it, by a base
  feature for what earlier items changed without being replayed. The
  item's state itself is asked for when the item first needs it, after its
  first definition was evaluated unless its translation reads it before
  (mitcad#701, [*An item's own state asked for when first needed*](f3d-performance.md#an-items-own-state-asked-for-when-first-needed-mitcad701));
  where it cannot be rebuilt, nothing of the try is kept and the item's
  definition is taken unchecked.
- Operations no item names that come right before an item's own in its
  blob, after the operation of the item before, may be the item's own: a
  pattern makes one per copy and names the last (mitcad#156). Where the
  replay is at the state before them, the item is tried from there first,
  in half its time; else as above, from the state right before its own.
  Before, a base feature brought every such pattern to its last copy but
  one (149 base features in the corpora, most before patterns). An item
  that has no definition there because inputs of it were not decoded (a
  path pattern's path) is not tried again from the state right before its
  own: it fails so on any bodies, and building that state (its last copy
  but one) took 6.6 s for a pattern of 372 copies of a body of 8 000
  faces (mitcad#658); its fallback brings its state from its start.
  Nor is an item one of whose results from there changed the bodies as
  those operations did together, by volume, and was refused by its faces
  alone (mitcad#5075, `own_operations_shown`): the operations are its
  own, and the state right before its last one already holds what its
  definitions make, which they would make again over it, the faces where
  they were (140 s for a pattern of 48 copies on a body of 323 faces). It
  goes on from its start without trying its definitions there again: to
  the retry on the exact state where its bodies carried an approximation,
  its recorded deviation and its fallback. A try cut short by its time or
  stopped shows nothing.
- An item whose operation the history holds but which left every body as
  it was, and which none of its definitions reproduces (each changes the
  bodies or fails; an item without a translation, such as a base feature
  that brings no body, stays as before), failed in the file: an extrusion
  that found no body to cut. It is
  skipped with a placeholder (`failed in the file: …`), and the bodies
  stay as the items before left them, with no base feature (mitcad#156);
  only a body that differs from the state by more than the geometric
  tolerance is brought to it (mitcad#285).
  The file stores no failure state of its own for it: the three state
  bytes of the item tail and its health object are those of a healthy
  item. An operation that changed a body (a feature that computed with a
  warning) is replayed as any other.
  The file still built such an extrusion's tool, and a later mirror of it
  mirrors that tool (mitcad#2711, `unchanged.rs`). Where one of its
  definitions tried is an earlier extrusion's but for some of that one's
  regions (the same sketch, operation, extent, start and direction: a
  cut of regions an earlier cut of the same sketch up to the same face
  removed), the earlier extrusion's tool holds its tool. A mirror whose
  object is such an item, and did not come in, mirrors that earlier
  extrusion instead of failing for want of it ("a patterned feature was
  not imported"): its tool mirrored as it is (Identical) first, then with
  the compute option read, inferred guesses the history checks (`its
  object changed nothing in the file: …`). Rebuilt at the mirrored place
  (Adjust), an extrusion up to a face on the original's side runs through
  the body between them. The tool mirrored is the earlier extrusion's
  whole tool: its regions the item does not name are mirrored too, so the
  history's check decides whether that is the file's state. Patterns of
  such an item stay as before.
- An item that names the operation an item before it already names (both
  have its result number), so that the history holds no operation of its
  own, and which none of its definitions reproduces, failed in the file
  too, translated or not: its state is the state before it (mitcad#343,
  [*A chamfer that names the rounding's operation before it*](f3d-rounds-3.md#a-chamfer-that-names-the-roundings-operation-before-it-round-11-of-mitcad343) below).
- A fillet or chamfer of either kind above (its operation left every body
  as it was, or it names an earlier item's operation) has its definitions
  translated and not evaluated (mitcad#5288, `failed_dressups.rs`): no
  rounding or bevel leaves its body as it was, so none of them can
  reproduce the state, and no retry on the exact state follows. It is
  skipped as failed in the file as above. Evaluated as before: an item
  whose operations before its own may be its own (`item_start`), an
  import without fallbacks, the learning dump, and an item whose
  deviating result the user keeps.
- A fillet or chamfer none of whose definitions built a result (each
  failed or was cut short by its time) is not tried again on the exact
  state where that retry keeps every body its definitions round or bevel
  (mitcad#5498, `retry.rs`): the bodies the retry brings in are ones those
  definitions do not touch, so it would evaluate the same definitions on
  the same bodies, in half the item's time. A retry that brings a rounded
  body in (it differs from the state, or the user chose to replace the
  matching bodies) is made as before, and so is the retry of an item one
  of whose definitions built a result.
- An extrusion, fillet or chamfer that gives its known state only
  approximately (beyond 1e-5) tries up to eight more definitions and
  keeps the closest; so does a pattern or mirror whose objects are
  inferred, above all the objects without the fillets and chamfers the
  file selected with them, tried before the file's own selection
  (mitcad#4080: six copies of an extrusion without their 0.5 mm rounding
  came within 5.6e-4 of the state, the file's selection with the
  rounding within 5.3e-10): a set of regions next to the right one, or the
  wrong reading of a two-distance chamfer or asymmetric fillet (the
  other reading is tried right after each definition; which face takes
  which distance is decoded for two-distance chamfers, and a distance and
  angle's face from the file's flag, *Named inputs*), can come within
  1e-3, and the
  difference grows in later items. A fillet or chamfer is replaced only
  by one that comes closer by a quarter at least: another edge set's
  rounding can come a little closer to a stored spline rounding by
  chance (4.0e-4 against 4.4e-4) and keep later items from building,
  while a right one came closer by half or more in every design looked
  at. A difference the bodies before it
  carried (from an earlier approximate item, such as a fillet stored as
  splines) is not the extrusion's own: one that comes within 1.5 times
  that difference of its state is taken as it is (no definition comes
  closer). Nor does any for an extrusion whose faces settle it: where
  every face its result made or changed lies on its state within the
  geometric tolerance, every face the file's operation made or changed
  lies on its result, and those faces account for the volume its change
  is off (as for the volume check below, by the faces each side changed),
  it is taken without trying the others (mitcad#658: a cut down the wall
  of a bin with 372 ribs, its volume 6.1e-4 off where its faces lay on
  the file's, tried eight more definitions of 2–10 s each on a body of
  8 000 faces before taking the first). The same holds for a fillet or
  chamfer, the first to come close, whose faces were found on its state
  (`settled_by_faces`, mitcad#4841; see `f3d-performance.md`): what is
  left is the file's own approximation of its blends (mitcad#4702: a
  cross rib's arms rounded whole by four chains,
  1.9e-5 off its state by the area of the file's cubic corner faces,
  tried its chains one after another for a minute before keeping the
  first).
- When an extrusion, or copies the history guessed (patterns and mirrors
  without decoded inputs), still gives its state only approximately, a
  base feature right after it brings the bodies that differ from the
  state by more than the geometric tolerance (0.01 mm) to it (a warning
  names it): the item stays parametric, but its difference does not
  reach later items, where it keeps a later state (a split, a mirror, the
  stored design) from matching. A body within the tolerance, the item's
  own among them, stays as the replay made it (mitcad#285). Other
  approximations (fillets stored as splines) are carried on.
- An item that gives no state on bodies carrying such an approximation
  (beyond 1e-5 from the state before it) is tried again, in half the
  time, after a base feature brings them to that state exactly (a warning
  names it); an item without a state of its own tries the replay's
  current state that way too. So does a fillet or chamfer with a state
  of its own that failed on the replay's bodies for another reason than a
  result not in the history (OCCT failed or crashed, an edge was not
  found), even on bodies within 1e-5 of the state: every solid comes from
  the stored state, whose edges are split otherwise (an `.ipt` part's
  rounding that crashed OCCT on the replay's bodies built on the stored
  ones). Before, only items without a state of their own were tried on
  the stored state, so an `.ipt` part whose features came to know their
  states lost such a rounding. Any other item one of whose definitions the
  geometry kernel failed on (an operation that failed or built an invalid
  shape, a taper that failed) is tried on the stored state the same way
  (mitcad#325: an extrusion whose decoded cut came out invalid on the
  replay's bodies). So are an offset of faces the kernel's offset leaves
  open and a delete of faces whose neighbours do not close the gap
  (mitcad#2557: both failed on bodies whose measures were the state's,
  where nothing was retried and the import could not tell the kernel's
  failure from what the bodies carry; with `--retry-bodies replace` they
  run on the stored bodies themselves).
- The note of an item that falls back says why its decoded definition (the
  first one not guessed) failed, where it failed and the guesses after it
  only built other results or nothing that reached a body: "fillet failed;
  … ; the other definitions: its result is not in the file's history". The
  note of the last definition tried alone named a symptom of the guesses,
  not the item's cause (mitcad#325: the census counted kernel failures of
  the decoded definition as "not in the file's history").
- An item without a known state must equal one of the next states before
  the state of the next item that has one (that state is the later
  item's; so are the fallbacks tried for it): exactly (measures within
  1e-5 and the same face count), else the closest within 1e-3. As it may match any of them, a join is not taken when its
  result, or the state it matches, has less volume on as many bodies than
  the bodies before it, nor a cut when it has more (a join can come
  within the tolerance of a later fillet's state by chance).
- A combine's tools that the file says it consumed (`isKeepToolBodies`
  false) stay in the ASM history as they were (the design no longer has
  them; its components' body lists leave them out). Where every tool is
  found by the item that made it and the combine's state holds each tool
  unchanged (the same stored body as in the state before it, with the
  replay's measures of the tool), those stored bodies are left out of the
  history from that state on and out of the
  stored design (`Oracle::retire`, mitcad#96): the combine is checked
  with its tools consumed, and they do not come back with a later base
  feature or the final comparison. Before, only a combine keeping its
  tools gave such a state, and the import kept bodies the design does
  not have.
- A combine can still select copies removed when a pattern was resized
  (mitcad#674). A tool reference is omitted only when its named body is
  absent from the file's own history state, has no producer and cannot
  resolve in the replay. A document GUID must be the local target's,
  proved by its producer's bodies. Ambiguous or unnamed recipes, body
  geometry evidence and unknown or external documents are kept strict.
  The remaining tools must all
  resolve and be nonempty; their selection counts as inferred. The same
  omission applies before consumed tools are retired, with the stored-id
  and geometry checks above unchanged. The decoded keep-tools flag stays
  authoritative: a cached tool in the ASM history is not evidence it was
  kept in the design.
- A combine whose target and tools are not decoded is found with the
  history (`combine_by_history`: the bodies the next states changed are
  its target and tools). With one changed body, the join that keeps its
  tool and the one that consumes it both match the state, as the state
  keeps a consumed tool as it was; the decoded operation goes first and,
  within it, the decoded keep-tools flag (mitcad#3925). A consuming join
  is matched without the tool (`history::without_merged`) and the tool's
  stored body is retired from that state on. Before, the join that keeps
  its tool came first: a reported design's join with its mirror image kept
  the image, which the file had consumed (its body record says it is out
  of the design), and a stored-bodies step at the end took the image out.
- The volume an item adds or removes must be the file's too (mitcad#121,
  `history::Change`): its measures within the tolerance relative to the
  bodies let a wrong rounding of a large body pass (a few per cent of a
  small change are below 1e-5 of the body). Its own difference is the
  smaller of its change's from the file's change (the item's state
  minus the state the bodies before it stand for) and its result's
  volume from the state's (the item may take away a difference the bodies
  carried), relative to the larger change; above 1 % the result is not
  taken (unless its faces settle it, below) and the next definition is
  tried (the note of an item that falls
  back says by how much its last one was off). A result that is the state
  exactly (the same faces, measures within 1e-5) and differences below
  1e-6 of the bodies' volume (the measures' noise) are not compared. The
  report gives the difference of each item taken (`change_difference`).
  The change is only as good as the measures: a through-all cut of two
  holes through a cylinder's wall was 2.6 % off (106.6 mm³) because the
  state's holes, bounded by cubics of 132 spans fitted to the
  intersection, were integrated with too few fixed Gauss points; every
  face is integrated span by span now (mitcad#139, mitcad#140,
  `docs/architecture.md`).
- Where the volumes do not settle an item (its own difference above
  0.5 %, `history::UNSETTLED`), its faces do (mitcad#138,
  `core/import-replay/src/geometric.rs`): a wrong rounding (its surface 0.15 mm off along its
  whole length), differences at the corners of a rounding only and the
  file's spline approximations (every face within 1e-4 mm, a thin layer
  over the body) all come to a few per cent of a small change. The faces
  the result made or changed (`Kernel::new_faces`: the faces of the
  changed bodies that the bodies before the item do not have, also as the
  same surface, area and centre) are measured against the state's faces,
  and the faces the file's operation made or changed (the state's against
  the state before it) against the result, at up to 16 points spread over
  each (`Kernel::boundary_distances`; 3000 a side at most, so a pattern's
  thousands of faces get fewer each). A face is off when a point lies
  farther than the geometric tolerance (`geometric::tolerance`, the
  option `geometric_tolerance`, 0.01 mm by default; mitcad#224). The result is taken when
  every face off on either side is a corner patch, at most 2 % of that
  side's new area (`geometric::CORNER`) and at most 0.3 mm off
  (`geometric::CORNER_DISTANCE`: the corners of roundings that are the
  file's lay 0.03–0.25 mm off, while corner faces 0.83 and 2.5 mm off were
  other corners), and together they hold at most
  5 % (`geometric::CORNERS`), none of them on a body the other side's item
  left as it was (each new face is measured against the other side's
  nearest body; where that body is one the other side did not change,
  a face off is a face the other side has no counterpart for, not a
  corner: mitcad#343), and when the faces account for the volume
  the change is off: at most twice their area times their distances
  (1e-5 mm at least each; the points are a sample, and a part of a face
  they miss shows in the volume: a cut whose end lay elsewhere on a face
  of 145 000 mm² was 67 mm³ off with every point on the file's faces). A main face off rejects the result,
  also within 1 %. A change more than 10 % off the file's is rejected
  without asking the faces (`history::DIFFERENT`: the differences they let
  pass came to 2–4 %). Where the faces cannot be measured (a state not
  rebuilt) the 1 % rule stays. The largest faces are measured first, and
  the measuring ends at a main face off (then the file's side is not
  measured): a point off a face takes the kernel milliseconds on a large
  body, and a rejected rounding of a design's large body took 10 s a
  definition before. The report gives the faces' verdict
  (`geometric_check`), the trace each side's new area and the faces off;
  where faces are off, the trace also lists every face of the result whose
  names the bodies before did not have, with its surface and area
  (mitcad#4304: a rounding of 4.5 mm² named after an edge between a wall
  and a rounding of another arm, which the body before had no edge
  between, showed that a way round the kernel's failure had continued the
  wall across that arm).
  For a result that is not the state at all, `MITCAD_IMPORT_TRACE_MISS`
  (with `MITCAD_IMPORT_TRACE`) traces where it differs, for the first three
  misses of an item: each side's new faces that lie off the other side
  (area, distance, the point) and the faces before it each side changed.
  It measures the largest faces first, for two seconds a side, and says
  how many it left; its time counts neither against the item's nor the
  import's (mitcad#6282: the trace of one missed pattern of 1077 copies ran
  past 12 minutes, and items fell back for the time theirs had taken).
  Where the final bodies lie off the stored ones but no item's check
  flags a face there (the faces measured are a sample of 16 points each),
  `MITCAD_IMPORT_TRACE_DEVIATION` (mitcad#4868) compares the replay's
  bodies after each modelling item with the item's history state by
  sample points (1000 a side, no boolean differences, ten seconds at
  most): the line `<item>: against its history state:` gives each side's
  largest distance and its point, so the first item whose result departs
  near the final bodies' farthest points shows. It rebuilds a released
  state when asked, so a traced import takes longer. A design's row in the
  designs test turns it on with `deviation trace: yes`
  (`tools/cli/f3d-design-rows.cmake`); the test then prints those lines.
  The first item whose bodies lie farther from its state than the
  geometric tolerance, either way, also names the faces where it departs
  (mitcad#5353, `core/import-replay/src/departure.rs`): before its line,
  `<item>: departing from its history state` counts the faces only the
  replay has and only the state has (paired as the face difference trace
  pairs them: by surface and area, then within the tolerance), and one
  line per face, at most twelve a side, gives its surface kind, area, box,
  distance from the two farthest points and its surface (a plane's point
  and normal, a cylinder's or cone's axis and radius, a sphere's or
  torus's centre and radii), the faces at the farthest points first. The
  points alone say where the replay leaves the file; these lines say which
  face it is and what the file has there, from the check that runs the
  design anyway.
- A result that the volumes settle (its own difference within 0.5 %) but
  that came within the tolerance of its state only loosely, an
  approximation the item made itself (its bodies further than 1e-5 from
  the state, `history::EXACT`, and further than 1.5 times the bodies
  before it were: `introduced`, `loose_distance`), has its faces asked
  as well (`geometric::faces_asked`, mitcad#4830): the volumes of a body
  of 8071 mm³ let a rounding 6.3e-5 off its state pass by volume alone,
  its ends at two chamfered corners 0.1 mm off the file's, with nothing
  that would have told a main face off. Its faces are measured as above,
  without a volume for them to account for (the volumes settled it; the
  file's roundings stored as splines lie a thin layer off within any
  tolerance); a main face off refuses it ("its result comes close to the
  file's by volume only (… % off), and its faces are not the file's
  beyond 0.01 mm: …") and the next definition is tried; corner patches
  may differ as above. Faces on bodies the other side's item left as they
  were are not judged there (`geometric::settled`): the volumes settle
  those bodies, and one of the file's faces 0.2-4.3 mm off on such a body
  while the volumes agree within 0.001-0.06 % is how the bodies were
  paired, not the result (a revolve, a thread and roundings parametric
  before were refused so in the first version of this check). The report
  gives the faces' verdict of such a result too (`geometric_check`). A
  result evaluated ahead, on a worker, is taken into the document before
  its faces are asked (`taken_in_before_its_check`, mitcad#4965): they are
  measured on the document's bodies, which it had not changed yet (see
  `f3d-performance.md`).
  Items matched within the looser tolerance for MitCad's own conventions
  (lofts with rails or end conditions, the fillet, chamfer and replace
  face options of `Candidate::tolerance`) keep the volume rule: their
  surfaces follow MitCad's rule and are not the file's by design (a loft
  along rails between circles, its volume 0.24 % off the file's, was
  refused by its faces in the check's first version). Copies of extrusions with other
  profiles (`with_other_profiles`) keep the volume rule.
  `MITCAD_IMPORT_DUMP` (a folder, with `MITCAD_IMPORT_TRACE`) writes the
  bodies each item's result is checked with as the kernel's B-rep data,
  `<number>-<item>.<which>.<n>.bin` (`number`: the trace's `item N: …`,
  so that items of one name in different components keep their own files;
  `which`: `replay-before`, `replay-after`, `state-before`, `state-after`),
  read in DRAW with `binrestore`: the item's operation run again on the
  file's own state before it tells whether a difference comes from the
  item or from the bodies before it (mitcad#4865). Each definition checked
  writes them again, so they hold the last one checked, and
  `replay-after` is the document's bodies, which a definition evaluated
  ahead on a worker is not in yet. The bodies the item ends with, the
  definition taken, are `<number>-<item>.taken.<n>.bin` (mitcad#4933).
  `MITCAD_IMPORT_DUMP_ITEMS` (item names separated by commas) limits the
  dump to those items (mitcad#5353); the designs test sets it for a row's
  `departure fails: <items>` and keeps the files of a failing run as
  `<id>.failed.dump/`.
  Each final body matched with a stored one is written with it before
  their comparison, `final-<file's body>-<replay's body>.replay.0.bin` and
  `final-<file's body>-<replay's body>.file.0.bin` (the replay's body as
  `F2_b0`: the components of one design often name their bodies alike,
  mitcad#5505), so that the comparison can be run on
  the two alone: `test_probe_compare_booleans` (geometry/analysis) times
  the stages of their boolean differences and every pair of faces they
  intersect (mitcad#5280; with `--edges` also every edge of each against
  the other's faces, and their most tolerant vertices and edges), and
  `test_probe_trace_cut` (geometry) runs the
  trace's cuts of them, the kernel's own with its phases
  (`MITCAD_BOOLEAN_TRACE`) and OCCT's alone exact and with fuzzy values,
  each with its time and pieces (mitcad#5505; the ctest
  `cli.f3d_trace_cut_probe` runs OCCT's exact cuts of 3282222f's F2.b0
  each way, prints their stages' times and fails when a cut stops, fails
  or gives a solid turned inside out, mitcad#5583). `MITCAD_IMPORT_DUMP_FINAL` (a folder, with
  `MITCAD_IMPORT_TRACE`) writes the final bodies only; the ctest
  `cli.f3d_compare_booleans_probe` prints the probe's figures for 5ef2dbd5,
  whose bodies `cli.f3d_compare_booleans_bodies` writes, and never fails
  (both twice a day, mitcad#5994).
  `MITCAD_IMPORT_TRACE_DIFF` (with `MITCAD_IMPORT_TRACE`: item names
  separated by commas, or `all`) traces, each time a definition's result
  is checked, the faces of the replay's bodies that the item's state lacks
  and those of the state the replay lacks, with their surfaces, areas,
  names and boxes, also where the volumes take the result and no face is
  measured: where a pattern's copies differ from the file's although the
  pattern came in by its volumes (mitcad#5101).
  `tools/import-dump/draw-helpers.tcl` has the DRAW procedures for this:
  the body of a dump holding given edges, an item's rounding run again on
  it, the faces in a box measured against another body, the faces and
  edges at a vertex (mitcad#5047).
- Lofts with end conditions or rails match within 5e-3, with a warning
  beyond 1e-3. MitCad builds their weights, angles and free ends by its
  own rule (`reference/sweeps-surfaces.md`, `loft`), while the file's surfaces may be
  fitted otherwise (between round sections the stored ones are not round,
  0.3–1.2 % below that rule; stored rails with end conditions differ too),
  so most of those fall back.

## Named inputs

Feature inputs in the streams name faces, edges and bodies as the body
blobs name theirs: every face and body of the ASM history carries
`generic_tag_attrib_def` names (a tag chosen by the operation that made
it and the operations that made and changed it), and an input's recipe
lists entities by such names (`core/f3d-decode/src/recipe.rs`,
`core/f3d-names/src/lib.rs`). The decoder rolls the `.smbh` blobs back to
just before the item (its `_f3d.result_no`) and finds them there
(`core/f3d-design/src/inputs.rs`):

- **Fillet and chamfer edges**: the edge between the faces named first
  and second; where several are, the one whose start and end touch the
  faces named third and fourth. Faces not in that state are looked for up
  to 24 states earlier (some recipes name a face as it was before later
  operations renamed it). The edge's middle point, length, ends and its
  own direction (`_f3d.direction`) go into its fingerprint; the import
  finds it by them and tries those edges first, then the history's
  guesses (*What the history settles*). What the learning dump settled
  (mitcad#96, [*Learning the undecoded inputs*](f3d-learning.md#learning-the-undecoded-inputs)):
  - an item's tail ends at its last reference to a health object (some
    fillets refer to one near their start too, and lost their name,
    state and edges);
  - a recipe whose first entity has a negative tag (`"-1029"`) names the
    edge itself first, then its faces; the blob gives edges such names
    too, which pick among the edges between the faces where they are one,
    else the faces after it decide;
  - a recipe may have a second entity list after the first (read over);
  - a set input says what its group selects (the `u32` after `ref
    2DF7DA30 | u32 0`): 8 edges, 16 faces (every edge between the face
    and another is rounded), 9 a face the next group's edges repeat
    (left out); a group without parameter holders belongs to the next
    group that has some;
  - n inputs of one item with the same names, where exactly n edges fit
    them (n edges between the same two faces, without end faces to tell
    them apart), take one edge each;
  - each edge input stores the edge's curve as the input saw it (a line,
    arc, elliptical arc or spline, `_f3d.curves`): where the names fit
    several edges, the curve picks the one that is the stored edge
    (mitcad#306, [*Stored edge curves*](f3d-learning.md#stored-edge-curves-mitcad306) below), before the tail's order and
    the n-of-n rule;
  - the import finds a closed edge by its circle or ellipse and length
    (the file gives its middle half way along its parameter, opposite its
    seam, which the replay puts elsewhere; an ellipse's axes follow from
    its two ends of an axis, its direction at the middle and its length), an open one whose middle is up to
    0.05 mm off by its length (the parameter middle of a B-spline or
    ellipse edge), an open one whose middle is within 0.01 mm and whose
    length is up to 2 % off (a blend's approximated length), an open one by
    its two ends (within 1e-3 mm) and a length up to 2 % off where its
    middle is further off (a blend's or spline's parameter middle lies
    elsewhere on the replay's curve), and an edge the replay splits into
    pieces: two or more edges of one body on its segment or circle whose
    lengths add up to its and, on an open edge, follow each other from its
    start to its end; an open edge that is not a line (an elliptical arc,
    a spline) by pieces that follow each other by their ends from its
    start to its end, when their lengths add up to its and the file's
    middle lies within 2 % of its length of them (looked for first along a
    face every piece lies on, then along faces each piece shares with the
    one before, then over any edges, mitcad#343)
    (`refs::dressup_edge_match`). Two edges between the
    same ends of the same length are not told apart;
  - a closed edge that is no circle or ellipse and that none of these
    finds, as a loop, wherever it starts (mitcad#6120): the decoder gives
    128 points round the file's edge (`_f3d.loop_points`), and the replay's
    closed edge of its length is it when each of those points lies on the
    replay's curve and 128 points along the replay's curve lie on the
    file's, all within the geometric tolerance
    (`refs::dressup_edge_match_on`, `refs/closed_loops.rs`). Two edges that
    fit are `ambiguous_in_replay`, the nearer one neither;
  - the geometric tolerance (mitcad#224, the import option
    `geometric_tolerance`, 0.01 mm by default): the replay's geometry
    differs from the file's by the kernels' noise (a chamfer built 1 µm
    otherwise moves the circle a later fillet names from z = 33.100 to
    33.099 mm). Where nothing is within the exact 1e-3 mm, the edge
    matcher looks again within the tolerance (the middle, the points on
    the file's circle, segment or ellipse, the ends, the sums of pieces),
    as do the lookups of faces through a point (`refs::resolve_face_where`,
    and `refs::face_resolved_uniquely` with the same tolerance), of edges
    by their middle (`refs::resolve_edge_where`) and of vertices
    (`refs::resolve_vertex`). The uniqueness rules stay: a decoded input
    found once within the tolerance is `read`; the item's report gives the
    largest such distance (`geometric_deviation`), the design's report the
    tolerance. Tolerances of 1e-3 mm or less turn the second look off;
  - the two edges of a sliver face (mitcad#224): a dressup that takes a
    face away exactly is built 1e-3 smaller (below), which leaves a strip
    that narrow where the file's two faces meet in one edge (two chamfers
    of 1 mm on the edges of a 2 mm band meet in a circle; the replay keeps
    a band 2 µm high). Where the edge found has a twin of its length on
    the file's curve within the geometric tolerance that shares a face
    with it (the strip), the file's edge is both (`refs::with_sliver_twin`;
    two such closed edges within 1e-3 are both, not ambiguous). A 0.2 mm
    fillet of the circle where such chamfers meet came `inferred` from the
    history's guess of both edges; it is `read` now;
  - the edge's body: the edge refers to its body's record like a body
    input does, so `_f3d.producer` and `_f3d.body_index` name the item that
    made the body. Bodies that touch have edges in the same place (the slot
    of one is the wedge of another); the import matches the edge among the
    bodies that item made first (`Importer::match_dressup_edge`), and among
    all bodies only where those hold none;
  - replay matches with midpoint-plus-length scores tied within
    `1e-9` mm in one body are refused (mitcad#106); coincident copies in
    different bodies of other items keep the existing first-body rule. Repeated aliases
    of the same body and edge name count once. Matcher failures distinguish
    `decoder_unresolved` (no decoded edge geometry and no single stored
    curve to take it from, mitcad#3987: [*Rolled-back fillets of a design
    without history*](#rolled-back-fillets-of-a-design-without-history-by-their-stored-edge-curves-mitcad3987)),
    `missing_fingerprint` (no external fingerprint geometry),
    `missing_in_replay`, and `ambiguous_in_replay`. Decoder input failure
    notes retain the edge set, input position and decoder's `found` reason.
    Recipe tails remain
    unused for replay matching until their semantics are proved;
  - a two-distance chamfer's first distance lies on the face left of the
    edge's own direction in the file (the face whose coedge runs along
    it, seen against the face's normal): the import sets `flip` so that
    the replay's first distance lands there (per tangent chain, by the
    most of its edges; sets of equal distances keep theirs), and the
    other reading stays a guess after it; a distance-and-angle chamfer's
    distance and angle lie on that face too where the file's flag
    (`isFlipped`) is off, on the other face where it is on (mitcad#343,
    round 16), whichever order the replay's edge name puts its faces in;
  - the edges found by their names are also tried one tangent chain at a
    time (a feature per chain), right after all at once. Two edges are
    one chain where an end of each lies within the import's geometric
    tolerance of the other's and their tangents are parallel there
    (mitcad#1343: an extrusion's end face whose loop joins the sketch's
    curves with the edges of the face it lies on has its edges' ends 1 to
    2 µm apart, which split a rounding of 44 edges round a ring into 9
    features that no longer built, and two more roundings after it).
    Every chain's edges are named on the body before the first chain's
    feature; where several of them lie between the same two faces their
    names carry a number, their place among the edges there, and a
    feature that rounds one of them shifts the numbers of the ones after
    it. Where the chains' order would shift a later chain's number, the
    chains go highest number first, which leaves the lower numbers where
    they were (mitcad#4450: twelve rib-top edges, three against each of
    four walls, failed with "edge …#2 no longer exists after …").
- **Bodies** of moves, splits, body patterns and mirrors: by their tags;
  the middle points of some of their edges let the import find them among
  its bodies (`refs::resolve_body`), else as the only body whose faces
  pass through those points (a replayed sweep or pipe has the stored
  surfaces but its seams and edges elsewhere). A mirror's joining is not
  decoded: separate copies are tried first, then joined ones.
- **Bodies by the item that made them** (mitcad#96): every body input
  also refers to the body's record, which names the timeline item that
  made the body (`_f3d.producer`) and, by the record's position among
  that item's own records, which of its bodies (`_f3d.body_index`;
  `core/f3d-design/src/build/producers.rs`). The import keeps what each
  item made (`producers.rs`): the bodies of the features made for it (a
  split's pieces from the bodies it split, which keep their ids; a
  combine's own bodies, the pieces a cut makes, without its target, which
  keeps the record of the item that made it: the combine's records are
  its new pieces only, so a removal that names the
  combine's first record takes the first new piece, not what is left of the
  target). A body
  input is found there first, then by its names (for an item with several
  bodies the names choose among them, else the index). Where base
  features took the item's state (a fallback), they bring every body that
  differs from the state, and a new body can take the id of one it
  replaces: there the names come first, then the base features' new
  bodies in the item's component. This also names bodies whose recipe
  does not decode (pipes' bodies, bodies later features changed: a
  split's bodies, combine tools) and the copies of a pattern, which the
  names alone cannot tell apart. Bodies made by items off the timeline
  (base features of other designs) are found by their names only.
- **Participants** of joins and cuts of extrusions: their body inputs,
  by the item that made each body (mitcad#96).
- **Thread faces**: the face named first (a `bounded_face` recipe names
  the faces around it next, which pick one of several); its cylinder
  (origin, axis as the file has it, radius) and a point inside it go into
  the fingerprint, and the import finds the face through the point. A
  face no state holds (a thread suppressed through the cut that made its
  holes) keeps its names only, and the import finds it by the side face
  its first name gives (mitcad#4532, `f3d-fallbacks.md`).
- Moves also get their transform, splits an origin or construction plane
  as the tool.
- **Inputs on other components' bodies** (mitcad#161): an extrusion's
  extent or profile face, a sweep's, pipe's or loft's path, rail and
  guide surfaces and a pattern's, mirror's or split's inputs that are in
  no state of the item's own history are looked for in the other
  components' histories at the item's point of the timeline: the state
  after the last item of that history's component before it, else up to
  24 states earlier. Where no item of the component with an operation
  comes before, the state before its first one after (mitcad#4134: bodies
  moved into a new component by an item of the parent, which names no
  operation of the new component's history, are that history's first
  state; a construction plane through three of their vertices, before the
  component's first feature, came in as a fixed plane). The faces of
  such moved bodies keep one name for each piece where the bodies split
  them, so the faces a vertex input names may meet at several vertices;
  for a construction plane, the one on the plane the file stores (within
  1e-3 mm) is the input, and with none or several on it, none is. A
  history blob belongs to the component whose items
  name most of its operations (where that blob is also the one whose
  operations the component's items name most). Result numbers follow
  the timeline only within a component, and the names' operation numbers
  need not be states of the history they are in (a component's history
  may start later in the numbering than its names). Such an input gets
  `_f3d.component` (the component's object id): its geometry is in that
  component's coordinates, and the import looks for it among that
  component's bodies. Fillets', chamfers', threads' and shells' inputs
  are on the bodies they change and are not looked for elsewhere. Backup
  corpus: 21 items of 17 files get such inputs.
- **Faces of any surface type** (mitcad#161): besides planes and
  cylinders, a face gets its surface type (`Cone`, `Sphere`, `Torus`,
  else `NurbsSurface`, with the analytic data) and a point inside it: on
  a free-form surface (a B-spline, a thread flank's ruled surface) the
  point of its parameters farthest inside the face's edges taken into
  them, on one of the rulings a ruled surface was built from, where it is
  exact; on a cone, sphere or torus half way across the face as for a
  cylinder. A free-form face also gets `_f3d.face_points`, points spread
  over it. The import takes any free-form face of the replay for a
  free-form face of the file.
- **Helical edges** (mitcad#161): an edge on a helix the decoder knows by
  samples gets its middle, ends, direction and length from the cubic
  through the samples (the straight segments between them were up to
  0.1 mm off a thread's helix and 0.15 % short).
- Combines, splits, patterns, mirrors and holes (mitcad#67): their
  selections (list inputs of bodies, faces, edges, features and planes),
  as SCHEMA.md §5.3 lists; the import builds them first and then, where
  the history checks the item, tries what the history suggests without
  them, so an input decoded wrongly or not found never makes the item
  worse.

Sketch curves carry their kind (construction, centre line) in their
sketch-curve part; the decoder gives `isConstruction` and `isCenterLine`
where they are set, so construction curves no longer split profiles.
Splines (their NURBS data), ellipses and elliptical arcs are decoded
since mitcad#154 ([*The published format descriptions*](f3d-undecoded.md#the-published-format-descriptions-mitcad154)); splines come in
as fixed splines, the decoder not telling fitted from control-point
ones, and a spline out of its sketch's plane is refused.

Parameters of the 2026 writers (class version 8) have their own layout;
before it was decoded their features had no parameters, and the import
fell back for most fillets, chamfers, revolves and patterns of such files.
A dimension's parameter also says whether the dimension is driven
(`isDriving: false`), and an offset dimension's flags whether it measures
a diameter about a line (`SketchLinearDiameterDimension`): sketches with
such dimensions keep their points once the parameters are known.

A driven dimension whose parameter the file has (and the import created)
gets that parameter as its read-only reference (mitcad#250, `reference`
in reference/core.md's *Values*): the parameter becomes the sketch's, with the
value the sketch measures, and expressions that use it follow; no
reference of the dimension's own is made beside it. The .ipt import's
driven dimensions between projected geometry with a parameter in the
part's table, and the FreeCAD import's named reference constraints, come
in the same way. Where the model refuses it (a feature before the sketch
uses the parameter), the sketch is added without these references.

## Sketch patterns, offsets and polygons

The decoder reads what these constraints keep beyond their entity lists
(SCHEMA.md, *Constraint*): a circular pattern's quantity and total angle,
a rectangular pattern's quantities, distances and directions (the copies
are the entities after the originals), and an offset's parent and child
chains, distance and dimension, from the offset object that refers to the
constraint. `sketch/groups.rs` translates them into what MitCad's own
sketch tools make, each checked against the stored geometry:

- **Polygon**: a construction circle about the centre through the
  corners, and equal sides (`sketch.polygon`).
- **Circular and rectangular patterns**: a `patterns` record whose copies
  are the file's copies, matched to the originals instance by instance
  (a full turn spreads the instances, a partial angle ends at it; a
  rectangular distance is the spacing or the whole extent, whichever the
  copies show). MitCad's second direction is its first turned a quarter
  and its spacings are positive: a negative distance turns the direction
  and its spacing becomes `-(d8)`, and the two directions are swapped
  where that keeps them at a right angle. The angle and spacings refer to
  the file's parameters, so a parameter edit moves the copies.
- **Rectangular patterns with suppressed instances** (mitcad#3359: a
  honeycomb vent of 9 hexagons out of 5 × 4 instances). The stream lists
  the originals first and then the copies of the instances present, so
  where fewer instances are present than the quantities make, the decoder
  cannot tell where the originals end (no `createdEntities`). The import
  then tries each split whose originals are as many entities as each
  present instance's copies, the most instances first, and matches the
  copies to the instances they lie at; the instances without copies are
  MitCad's `skipped` ones (the pattern's whole entity list must be
  matched). Directions that are not at right angles (rows 60° apart) are
  MitCad's `direction2`. A symmetric direction of an even count (its
  instances one more on one side of the originals than on the other) is
  MitCad's symmetric direction of the next odd count, the end instance the
  file does not have skipped.
- **Circular patterns with suppressed instances** (mitcad#3768: a dial's
  ticks, six instances over a full turn with three of them suppressed).
  After the quantity the constraint keeps a `u32` (zero in every file
  seen) and the suppressed instances, `u32 n | n × u32`, numbered from the
  originals (0) the way the angle turns (`suppressedInstances`). The stream
  lists only the copies of the instances present, so the copies are the
  entities after the first n / (instances present). The suppressed
  instances are MitCad's `skipped` ones; the others must each have their
  copies where the pattern puts them.
- **Offset** of lines, arcs and circles: each offset curve parallel to its
  source at the distance (a `line_distance`), or concentric with it with a
  radius gap (below), all with one parameter, and an `offsets` record
  (curves, results, side as `sketch.offset` orders the chain). The record
  lists the curves in the order of their chain (from a curve with a free
  end, else the first, through shared end points), as the model takes
  them, not in the file's order (mitcad#2899: listed in the file's order,
  one source of a stepped outline ran the wrong way along the chain and
  its result was solved 2 mm away on the other side). Sources whose
  offset vanished at the distance (corners smaller than the distance;
  the file lists them, with no curve of their own) stay in the chain,
  listed as `dropped` (mitcad#4004: given only the sources with a
  result, the model took two curves that do not meet for neighbours and
  seeded the results 3 to 6 mm off, and the sketch came in with its
  constraints inactive). The free ends of the results (an open chain's
  first and last result ends, which no other curve goes through) that the
  file has off their sources' ends, run on or cut back along their lines,
  are the record's `shifts` (mitcad#4085, the model's free-end shifts of
  mitcad#2277: a line's end by a distance along its source's direction, an
  arc's by an angle): without them the solve put them back on their
  sources' ends, 3 mm off the file's in a stand's five zig-zag offsets, and
  the sketch came in with everything inactive. The file's
  offset dimension, whose parameter is signed by the side, stands for the
  offset: a negative one gets a parameter of its own,
  `<name>_offset = -(<name>)`, which the sketch adopts.
- **Offset of a chain with a spline, an ellipse or an elliptical arc**
  (mitcad#3977, mitcad#4014; `sketch/groups/
  spline_offset.rs`): MitCad computes such an offset itself, a derived
  offset whose spline is its own cubic fit of the exact offset, so the
  file's curves are not kept as they are. The import computes MitCad's
  offset of the file's source chain at the file's distance, with sharp
  outer corners (the offsets run on to where they cross, a spline's
  straight along its end tangent, as the file's offset has them:
  `"sharp": true`) or round ones, to either side, and takes the first
  whose every curve is one of the file's offset curves within the
  import's geometric tolerance (a spline sampled both ways). The file's
  curves are then the offset's results: lines and arcs as they are (a
  line turned to run along the chain), a spline with the knots and
  control points the offset gives it (the stored curve's own control
  points are left out). The source chain's curves and the offset curves
  end at the file's sketch points where they meet (a fitted spline too,
  which otherwise keeps points of its own), so the model follows the
  chain by its shared points and the offset's corner is one point. Two
  source curves that end at one place with a point each (linked curves of
  two projections, 2e-12 mm apart; closer than 1e-5 mm, no other end of
  the chain there) are joined too: the points keep their ids and a
  Coincident holds them, through which the model follows the chain as one
  (mitcad#3832); before, such an offset was left out ("its source curves
  do not join into one chain", mitcad#4134). What
  vanishes at the distance (curves of the chain whose offsets the others
  cross beyond) is the record's `dropped`; an offset that falls into
  several outlines is left out. Before, such an offset was left out and
  its curves came in as plain curves, the spline's start apart from the
  line it was cut at (a revolution of the profile was not closed).
  Chains with an elliptical arc and a whole ellipse are read the same way
  (mitcad#4014): the arc's offset runs on straight along its end tangent
  at a sharp outer corner as a spline's does, and a whole ellipse's offset
  is one closed spline that starts and ends at one point (the file's
  point where the file's curve starts at the same place, else a point of
  its own; the record has no `sharp`, as it has no corners). Before, such
  an offset was left out ("offsets of the kind ellipse are not
  supported").
- **Offset of lines and arcs with both kinds of outer corner**
  (mitcad#4016): the file's offset runs its curves on to where they
  cross at an outer corner, and closes with an arc about the corner only
  one whose offsets do not cross however far they run on (a line's
  offset passing a small arc's offset circle). Where MitCad's derived
  offset with round outer corners does not make the file's curves and
  the one with sharp corners does (which keeps such a corner round), the
  offset comes in as the latter, as an offset of a chain with a spline
  does (`spline_offset::runs_on`). Before, its round corners alone were
  recorded, the model's offset rounded the other outer corner too, and
  the sketch came in partial ("the corner at join 1 changed").
- **Concentric circle dimension**, and the radius of an offset arc: a
  construction line along a radius from one circle to the other,
  horizontal or vertical toward the dimension's text, its ends on the
  circles and the centre on it, whose length is the dimension.

## Threads, tapped holes and sheets

The decoder reads a thread's object (SCHEMA.md, *ThreadFeature*): its
type, size, designation, class, side, diameters and pitch, whether it is
modelled and over the whole face, and which end a partial one is
measured from; a tapped hole's thread is the hole's sub-item, read alike.
The translation (`ops.rs`, `reference/import-export.md` *Dump IR features and their MitCad definitions*):

- **Threads**: a `thread` on the faces found through the history, with
  the size MitCad's table lists (ISO metric, the whole ISO 261 series up to
  M300 (mitcad#7866), above M68 with fine pitches only, with the fine pitches of
  optics `M42x1`, `M42x0.75`, `M48x0.75`, `M50x0.75`, `M52x0.75` and
  `M55x0.75` (mitcad#3869), `M36x1` (mitcad#3908) and the finer pitches of
  ISO 261's clause 5.4 (`M10x0.5`, mitcad#7006), also the `M` sizes of other
  metric types; the forming (tapping) screw threads `ST3.5x1.3`, also
  stored without the `ST`; Unified; the parallel pipe threads `G <size>-<tpi>` as
  MitCad's `G <size>`). A class MitCad does not list for the face's side
  is left out (it only labels the thread), with a note. A partial thread
  starts at the end the file's cylinder axis points to (or the other):
  where MitCad's cylinder of the face runs the other way, the ends swap.
  Sizes MitCad lacks fall back. A cylindrical face the file keeps whole
  may be in pieces in the replay (a join across a bore splits it where
  the file's face goes on): the thread is tried first on the face with the
  pieces of the same cylinder end to end with it (a modelled thread one
  per piece, each piece's start angle measured), then on the face alone.
- **Sized faces**: a thread in the file, a cosmetic one too, also sizes
  its whole faces, an external one to the thread's major diameter, an
  internal one to its minor diameter (the reference models: a bolt of 10
  mm becomes 9.85 mm with an M10 thread). The translation first puts an
  `offset_face` of each face to that diameter before the `thread`. A
  chamfer at an end of the face (a cone about its axis from the face's end
  circle, narrowing away from a shaft or widening away from a bore) moves
  with it along the radius, as the bodies stored after the thread show it
  (mitcad#335): a 2 mm chamfer at a 16 mm bolt's free end, sized to
  15.822 mm, still starts where the face ends, and its circle on the end
  face shrinks by as much (the chamfer of the sized face). Each such cone
  gets an `offset_face` of the radial step times the cosine of its angle
  to the axis. (The sizing of the face alone left the cone, and the thread
  on the bolt took 5.1 mm³ (0.9 %) less than the file's, the cone up to
  0.063 mm off; the profile itself, measured across the stored thread
  along the axis at radii 0.01 mm apart, matched the stored flanks, crests
  and roots within 1e-4 mm.) Where
  that does not build (offsets of faces of stored bodies often do not),
  a tube of the material between the two radii along the face (two
  `cylinder`s, one combined out of the other) is cut from or joined to
  the body, and the thread goes on the tube's side; then the thread alone
  is tried. The offset is given 2 s (mitcad#68: offsetting a face of a
  large or stored body took 38 s where the tube then took 1.3 s) on the
  import's clock, which leaves the machine's load out ([time
  limits](f3d-performance.md#time-limit-stop-and-hangs), mitcad#874):
  the two routes do not give the same faces, so the route must not hang
  on the load. In a debug build a thread's offset took 0.9 s; beside
  four other imports on a busy machine it ran past 2 s of the wall clock
  (pinned to two processors: 2.65 s), the thread came in on the tube's
  faces, and a rounding along the thread later failed on them and ran out
  of its item's time. A debug build's checks scale the 2 s with the own
  start's time (`own_start_time_scale`), as it is a release build's
  time. For a
  cosmetic thread the volume the sizing adds ranks them against the
  history's change, so a thread whose state shows no sizing is tried
  alone first. Where a face has such cones, the sizing of the face alone,
  its cones where they are, is tried after the one that moves them
  (mitcad#4160: a G 1 thread on a fitting whose short chamfer cones the
  file left in place came in that way only).
- **Rounded Whitworth threads** (mitcad#4160): a modelled thread of the
  Whitworth standard (BSW, BSF, the parallel pipe threads `G`) comes in
  with `rounded`, the crests and roots rounded as the standard's profile
  and the bodies the file stores have them (a crest one arc tangent to
  both flanks, a root two arcs with a flat between them where the
  diameters leave room). A right-hand external one's start angle is read
  from the seam as other threads' are, a quarter turn back
  (`WHITWORTH_PHASE` in `ops.rs`; the file draws the 55-degree profile
  from a crest's top, so the groove's middle lies half a pitch from the
  helix's start, a quarter of a pitch for the 60-degree one); an internal
  one's angle is measured. Its faces are whole over all the turns, as a
  flat profile's are (`whole_faces`, below).
- **Whole thread faces** (mitcad#4833): every modelled thread the import
  brings in, and a tapped hole's thread on its walls, has `whole_faces`:
  the thread's pieces, a face a turn as MitCad builds them, joined into
  one face per flank, root and crest over all the turns, as the file keeps
  them (the geometry unchanged; core/model-api/src/reference/holes-machine-elements.md, "A
  modelled thread's faces whole"). Before, the replayed bodies had many
  more faces than the file's (a tapped hole's thread 72 against the
  file's 19 at its item), so the items' face counts never matched their
  states and the final comparison could not measure the threaded bodies'
  surfaces (over 300 faces).
- **Tapped holes**: the hole's own history state has the bore of its
  diameter parameter; the file's thread widens it to the thread's minor
  diameter in an operation of its own (about 1e-4 of the volume). The hole
  comes in with that bore and a `thread` feature on its walls
  (`hole<i>.wall`, from the hole's start, the wall's low end, for a
  partial thread), not with the hole's own `thread`, which would make the
  bore MitCad's basic minor diameter; then the minor diameter and the hole
  without its thread are tried. Where the history state right after the
  hole's own is that widening (mitcad#4835: no item names it, its solids
  pair with the hole's state's with as many faces, and it removes up to
  twice the share `(minor / diameter)² - 1` of what the hole removed,
  `ops::bore_widened_after`), the minor diameter comes first: the hole's
  own state takes it within the tolerance, and the bodies after it are the
  file's (before, every later item and the final bodies kept bores 2 µm
  narrower in radius, 0.4 mm³ a hole on one design). On a large body the
  widening is below the measures' noise relative to the body (mitcad#4898:
  18 bores widened by 4 µm in diameter took 6.4 mm³ of a body of 10.5 dm³,
  0.6e-6 of it, under the noise of 1e-6, and went unnoticed); it then
  counts where it is above the measures' rounding (1e-9 of the body: the
  integrals of the same stored faces measure alike), at least half and at
  most twice the bores' share, and the area changes the other way than the
  volume (the bores' walls grow as the material goes). Holes placed by the
  history are tried on all bodies, then on the bodies they go into only,
  and through all where the depth is not decoded.
- **Modelled threads** (mitcad#57): a `thread` with `modeled`, the
  file's `diameters` (`majorDiameter`, `minorDiameter`, `pitchDiameter`
  of `threadInfo`) and an `angle`, one per face, tried first on the faces
  as they are (the thread sizes its part of the face itself), then after
  the sizing above. The profile was found by measuring the bodies stored
  in the files: the basic profile of ISO 68-1 (flanks at 30° to the
  radius, the thread half a pitch wide at the pitch diameter) cut off by
  flat crests and roots at the class's major and minor diameters (the
  middles of the tolerances; no rounding), along the whole face and ended
  by the planes of the face's ends: a cone or countersink beyond an end
  (a bolt's end chamfer, a countersink above a tapped hole) keeps its lip
  unthreaded, so the import's modelled threads, a tapped hole's too, have
  `ends` `flat` (mitcad#1302; the file's threads have no end chamfers).
  The reference model's M10x1.5 6g bolt
  (9.85/8.141/8.928 mm) has 3.2e-5 less volume than that exact profile
  (its flanks are fitted splines), and the thread replaces the material:
  an internal M10x1.5 6H thread on a 10 mm bore in a corpus design adds
  the teeth inside the bore down to the minor diameter, the exact
  profile's 234.334 mm³ against the stored 234.334 mm³. Where the helix
  starts is not decoded; the import measures it on the next history
  states (which half of a pitch at the pitch diameter is empty, at four
  angles about the axis) and turns the thread to it, else angle 0. It
  measures where segments along the axis cross the stored bodies' faces
  (`Kernel::segment_crossings`, intersecting only the faces near them):
  classifying the points against every spline face of a stored thread
  took about 5 s a thread, the crossings take milliseconds (mitcad#68). The
  reference bolt and a corpus design's nut, both on axes along +Z, start
  where MitCad's angle 0 does. The groove's middle at each angle is the
  middle of the stretch between the crossings where the segment leaves
  and enters the material, and the angle is kept to 1e-4° (mitcad#161:
  the 48 samples a pitch and tenths of a degree placed a thread's flanks
  up to 0.015 mm off, too far for a sweep guided by the flank to find
  it; now within a micrometre). Region probes (*What the history
  settles*) classify their points the same way, by where a segment from
  each point along the sketch's normal out of the body crosses it (they
  took a minute for a sketch of 80 regions beside a stored thread of 720
  spline faces).
  Whitworth and ISO 7-1 threads fall back (MitCad models only 60°
  threads; NPT tapered, mitcad#733). A tapped hole with a modelled thread
  gets a modelled `thread` on its walls at the angle its state shows,
  measured on the hole made alone first (the walls do not exist before
  the hole, mitcad#733).
- **Sheets** (surface bodies): the history's matching compares solids
  only. The sheets of a state come in with the fallbacks that take it, and
  those of the last state at the end, as stored bodies (base features);
  joins, cuts and intersections without participants then name their
  component's solids, so that the sheets are left alone as the file's
  solid operations leave them. Without a history the file's sheets are not
  told from the feature tools and sketch faces its blobs also keep, and
  stay out.

## Sweeps, pipes and lofts

The decoder reads their inputs (SCHEMA.md, *SweepFeature*, *PipeFeature*,
*LoftFeature*; `core/f3d-design/src/build/sweeps.rs`):

- **Paths, guide rails, centre lines and rails**: lists of sketch curves,
  named by the ids the sketch's curves carry (`crv_primary_id`,
  `crv_secondary_id`), or of edges, found in the history as fillet edges
  are (*Named inputs*), as the dumps' `PathEntity` items.
- **Profiles**: a sweep's and a loft section's sketch, from its profile
  source; which of the sketch's regions is not stored in a form decoded.
- **Loft sections** in order: a sketch profile, a sketch point (by its
  `pt_tag`) or a path of a body's edges; the first and last sections'
  end conditions (free, tangent, smooth, direction, tangent point) with
  their weight and angle parameters.
- **Operations** of all three (a pipe's from one design only).

Not decoded: a sweep's direction and rail scaling and participant
bodies. Edges of other components (through their occurrences) are
recognised and make the item fall back. Guide surfaces are found in the
history as other face inputs are (mitcad#161, *Named inputs*): a point
inside each, and more points spread over a free-form one; `sweeps.rs`
translates them into `guide_surfaces` (mitcad#157): the face through the
point among the bodies of the component the decoder found it in, and
every piece of it where the replay splits it (the faces through the
other points, and pieces of the same face that go on smoothly across an
edge). A path or guide surface on another component's body (the file's
assembly context: a nut's thread swept along the mating part's flank)
links that body (`body_links`, as a combine's `tool_links`), and the
sweep goes into its profile's component. A path edge the replay splits
(a thread's helix, one edge per turn) is found as the chain of edges
that go on smoothly from its start to its end with its length and
middle (`refs::resolve_edge_chain`). A guide rail given beside guide
surfaces is not used.

The corpus case (backup f262, item 9: a profile across a nut's thread
swept along the crest of the mating part's thread, guided by its flank)
gets its inputs, links and definitions. The profile is taller than the
thread's pitch, so the sweep passes over itself six times. It fell back
for two reasons (mitcad#2836): the crest passes the profile's band on
either side, equally near, so the path crosses the profile's plane twice,
and the geometry took the crossing nearer the middle of the profile's
bounds, a pitch from the file's (its body lay 5 mm off along the axis);
and swept in 8 pieces along the crest with the flank's normal (3 s each)
the pieces' fuse did not finish in the item's time (unhurried, it took
over three minutes and gave an invalid solid). The profile now lies at
the crossing nearest to its regions, the first along the path of equally
near ones, and a guided sweep along a helix whose guide surfaces turn with
it is the screw motion, built in exact pieces as the helix feature's
overlapping turns (`reference/sweeps-surfaces.md`, *Guided sweeps along a helix*).

`sweeps.rs` translates them with what the history settles: a profile's
region (a sweep's sets as for extrusions; a loft's one region per
section, probed ones first, at most twelve choices of all sections), a
second fraction 0 as none first (a profile at the path's end), both
directions where a partial extent or a rail makes them differ (with a
rail the file's direction flag reads the other way: the reference
models' rail sweep, flipped, is MitCad's sweep without `flip`), a rail's
point where it crosses the plane square to the path (`rail_point`
`plane`, mitcad#469), the
perpendicular orientation before the parallel one, a rail's scaling
before stretching and none, a solid circular pipe before a hollow one
and the square and triangular sections, and, without participants, a
join or cut on all bodies, then on those the history changed, then a
join as a new body. The reference models'
sweeps and lofts come in from their streams as from their dumps
(`test_f3d_import --models`). The corpus's sweep, a cut swept only
backwards from a profile at the path's end along a path with a slight
kink between its curves, comes in parametric since MitCad's sweep rounds
corners whose mitre does not build (mitcad#56).

## Path patterns (mitcad#468)

A path pattern item (`PathPatternFeature`) becomes MitCad's
`path_pattern` (`ops.rs`, `reference/solid-features.md` *Patterns*):

| The file's | MitCad's |
|---|---|
| `inputEntities` (bodies, features or faces of one body, as a rectangular pattern's) | `objects` |
| `path`: one sketch curve | `{"sketch", "curve"}` |
| `path`: several lines and arcs of one sketch (mitcad#464) | `{"sketch", "curves"}`, joined end to end as a sweep's path |
| `path`: edges | not translated: MitCad's path pattern follows sketch curves only (the item falls back, the report names the reason) |
| `quantity`, `distance` | `quantity`, `distance` (arc length along the path) |
| `patternDistanceType` Spacing / Extent | `distance_type` `spacing` / `extent`; a symmetric pattern's extent, which the file measures to one side, times (q − 1) / ⌊q / 2⌋ (mitcad#6249) |
| `startPoint`, `isFlipDirection`, `isOrientationAlongPath`, `isSymmetric` | `start`, `flip`, `along_path`, `symmetric` |
| the stream decoder's objects' centre (`_f3d_objects_center`, cm, mitcad#673) | `start_point` (mm): the original sits at the path's point nearest to it |
| the stream decoder's count of the bodies the pattern made (`_f3d_new_bodies`), 0 for a pattern of features | `combine`: the copies of a feature that made a new body join its body |
| `patternComputeOption`, `suppressedElementsIds` | `compute`, `suppressed_elements` |

The stream decoder (`core/f3d-design/src/build/patterns.rs`, `path`)
reads the item's class and its data object: the objects (the item's
first selection), the quantity (its integer input), the distance (the
`PathPatternDelta` parameter), the path (a list input of entity and edge
inputs, read as a sweep's path), the flags and the objects' centre, and
after the body records the tail a rectangular pattern also has: the
compute option, the distance type and the suppressed element numbers
(only an empty list is read). The data object holds, after its root
part:

`u8 | u32 | ref quantity holder | u32 | ref distance holder | 5 bytes |
f64[3] centre | u8 1 | u8 flip | u8 along path | u8 symmetric | ref path
input | f64 | ref distance holder | ref key point | 8 bytes | u32 n | n
body records | 8 bytes | u32 compute | u32 kind | i32 -1 | …`

The layout comes from two path patterns: the reference model's (a body
patterned four times along a straight sketch line, spacing, none of the
flags set; its decoded fields are its dump's,
`core/f3d/tests/read/design_models.rs`) and the one design of the corpora
with one (`b832916a`, mitcad#658, mitcad#673: 372 copies of a rib's
extrusion and its rounding along the closed outline of a bin, by extent,
identical, one body record). The reference model, without body records,
did not tell the 8 zero bytes before the count from those after the
records (16 bytes after the count were read before); the design's record
places the count after the first 8. The `f64[3]` is the patterned
objects' centre in cm (the reference model's cube's, (0.25, 0.25,
0.25)), not a point of the path: the design's ribs' centre lies 61 mm
above the outline, 3 mm along one of its straight sides. Of the four
bytes before the path input, the first is 1 in both; the design sets the
third and turns its copies along the path (without it the copies on the
other sides stand across the wall), the reference model none. The
second and the fourth are read as the flip and the symmetry, in the
order the settings are listed elsewhere; both are 0 in both files, so
neither file confirms them (along a closed path whose copies go round
it once, flipped and symmetric copies lie at the same places). The
`startPoint` the API gives (a fraction, 0 in the reference model's dump)
is not found among the bytes; the 8 zero bytes before the body-record
count may hold it.

The original's place on the path is where the path comes nearest the
objects' centre (`start_point`): the reference model's comes in as with
`start` 0 (its line starts under the cube), the design's ribs where the
centre lies by its side. Along a closed chain (the design's outline of
eight lines and arcs) the copies go round it again past its end; the
design's extent, the outline's length less 2 mm, spaces its 372 copies
evenly round it (`reference/solid-features.md` *Patterns*).

The pattern makes no body (the item object's own `u32 0 | u32 n` body
records, as a mirror's `combine`, are none) while it copies a feature
that made a new body (the rib's extrusion, whose body the outline's
extrusion then joined): the file keeps the copies in that body. The
import sets `combine`, and MitCad's pattern joins the copies' bodies to
it in one operation (a compound of them, as they are apart). The copies
of the feature's own solid cannot carry the rounding patterned with it,
which that body holds at every copy, so only the definition that
repeats the rounding on the copies is tried there (the one without it
took 7–11 s of the item's 30 s).

The reference model comes in parametric and verified against its
history state both from its stream (every setting read since
mitcad#673; before, the defaults, inputs inferred) and from its dump
(every setting read): `test_f3d_import --models` (the ctest
`f3d.models_loft`) checks it with the reference lofts and sweeps, its
four bodies' total volume against the dump's final bodies. The design's
pattern is parametric with its inputs read (the `f3d.corpus_designs`
entry of `b832916a`): 13 s for its 372 copies, rounded on each copy
(2.7 s, finding each copy's edges on its own body from where the last
was found: scanning every body for every copy took 5 s) and joined to
the body (8.4 s, OCCT's boolean and the result's check), within 5 GB.

## What the history settles

The history picks what the stream decoder cannot tell, by trying
candidates against the next state:

- **Face profiles.** An extrusion without a decoded profile may extrude a
  planar face: faces whose area times the distance equals the state's
  volume change become a sketch on the face with its boundary projected
  (linked), and that region is extruded (outwards first; inwards first for
  a cut; on the side of the state's new body). These are tried before the
  last sketch before the item. A join that touches no body is also tried
  as a new body when the state has one more. The faces the decoder reads
  in the profile ([*Parts of items, face profiles and sketch heights*](f3d-components.md#parts-of-items-face-profiles-and-sketch-heights)
  below) come before these guesses.
- **Extrusions whose sketch the file no longer has** (mitcad#3359,
  `features/history_profiles.rs`). A sketch deleted after the
  extrusions made from it leaves their extents and operation in the file,
  but their profile records name curves no sketch has, and there is no
  sketch before them to take regions from. The item's result in the
  history is a prism along the extrusion: its new body, or the material
  its cut removed (a join added: `changed_pieces`). A body is a prism
  along an axis when two planar caps lie at right angles to it with the
  same area, every other face is a plane or cylinder parallel to it (or a
  free-form wall) and its volume is the cap's area times its length. The
  cap's edges (lines, circles and circular arcs, an edge two pieces of a
  split cap share left out), read from the history's body exactly, become
  a sketch on the cap's plane: a planar face of the replay there, else the
  parallel origin plane moved there. Its regions inside the cap (the
  even-odd rule against the cap's edges, their area the cap's within 2 %)
  are extruded by the file's own distance parameter with its operation,
  along the prism from either cap, each way (a cut whose profile reaches
  past the body removes the part over the material, which cuts the same,
  from whichever cap); where the pieces are shorter than the distance (a
  cut whose profile lay off the material, 30 mm through a 2.5 mm plate),
  also from the planes where the distance ends at the far caps. The axes
  whose pieces have no side on the changed bodies' own faces come first (a
  side there is a profile cut back to the material: a cut along a plate
  whose profile spans just its thickness, where the file's profile went
  past it, leaves a skin when the plate is made thicker, as one of the
  bracket's cuts did, so that a later chamfer lost its edge), then those
  along which every piece is as long as the distance, then the shortest; every definition has the same volume estimate (the pieces'
  own volume), so that the import's ranking keeps this order, and
  participants that leave out a body the history shows changed are not
  offered (a decoded body the cut does not reach). Every profile is
  offered with its first participants before any with the others, since
  only so many definitions of an item are tried. The profile is inferred (its sketch's curves are
  fixed geometry, as the file has none), the distance and the operation
  are the file's: editing the distance rebuilds the item and those after
  it. Untapered one-sided distances from the profile plane only. The
  reported bracket's ten extrusions of deleted sketches (three new bodies
  of 2.5 to 10 mm, seven cuts) came in as the file's bodies before
  (`cli.f3d_reported_deleted_sketches`).
- **Extrusions of sketch texts the file no longer has** (mitcad#4030,
  `features/history_profiles.rs`, `cap_starts`). A text deleted from its
  sketch after the extrusions that use it were made leaves those
  extrusions' text profiles naming an object the file no longer has
  (`_f3d_missing_texts`, mitcad#332): nothing in the file keeps the text's
  string, font or glyphs, and the application that wrote the file reports
  the items' references as failed and solves them from the geometry it
  cached. The sketch is still there, and the extrusion starts in its plane
  (the profile plane), so the profile is read from the item's result as for
  an extrusion whose sketch is gone, with one difference: the caps are
  moved into the sketch's plane alone (the caps nearer to it), not tried
  from either end. A cut that deepens the pockets an earlier cut of the
  same letters made removes only the part below their floors, a prism
  shorter than its distance, but starts where the file's cut starts; from
  the pockets' floors or from the far end it would build the same bodies
  on another plane. The sketch of the letters is a sketch of their own on
  that plane (the face there), the profile inferred, the distance and the
  operation the file's. Where the history shows no prism, the item falls
  back with "its profile is N sketch texts the file no longer has" as
  before. The rank 47 corpus design of the other chain (34 items): two
  signs of straight lines (12 and 4 of them) on a dial's bottom, cut
  0.5 mm into it, cut 3 mm and made as 2 mm bodies of their own, came in
  as the file's bodies before and are parametric now, each checked
  against its history state (`f3d.corpus_designs`).
- **Extrusions whose curves the sketch no longer has** (mitcad#5091,
  `features/history_profiles.rs`, `Gone::Curves`). A profile whose loop
  records name only curves the sketch no longer has (the curves deleted
  from the sketch after the item was made; `profiles::gone_curves`, every
  record without a curve of the sketch) has no region of the sketch as its
  profile by the file's records: the application that wrote the file
  reports the profile reference as lost and keeps the item's cached
  result. The sketch is still there and the extrusion starts in its plane,
  so the profile is read from the item's result as for sketch texts the
  file no longer has (the caps moved into the sketch's plane alone, a
  sketch of their own on the face there, the profile inferred, the
  distance and the operation the file's). These definitions come after
  the decoded ones and before the guesses ranked by their volumes, and
  stand alone where the sketch has no region left; a profile that lost
  only some of its curves keeps its regions alone (mitcad#4016), and where
  none of the definitions gives the state, the note says which curves are
  gone, as before (mitcad#4649, `stale_profiles.rs`). The rank 133 corpus
  design of the other chain: a plug's cut through its 10 mm disk of a
  circle of radius 27.5 deleted from the sketch on the disk's face, which
  then kept only the disk's projected edge (radius 30), whose one region
  cut the whole disk away; the cut fell back and is parametric now
  (the design's row in `f3d.corpus_designs` checks it, item 93 among its
  `carried:` items, mitcad#5252).
- **A Move Face whose face the decoder does not find** (mitcad#3359): a
  face record without geometry that the history's state does not hold
  either. With one such face, each named face of the bodies of the item's
  component the history shows changed is moved alone by the decoded
  motion, as a guess the history checks (the bracket's second move of a
  hole's wall, the moved face found by the file's history).
- **Profiles.** The decoder reads the loops of the profiles an extrusion
  or revolution selected (`_f3d_profile_loops`, mitcad#96: the file's
  curve ids, which piece of each curve, outer loop or hole, the pieces a
  profile is split into). `core/import-replay/src/profiles.rs` maps them onto MitCad's
  regions: a listed profile is a face (its outer loops less its holes),
  and a region is selected when its inside point lies inside one by the
  even-odd rule against the listed curve pieces, with the file's curve
  geometry (a curve cut where the other curves of its loop cross it, the
  pieces numbered along its parameter; lines, arcs, circles, ellipses,
  elliptical arcs and splines, the last three met numerically), and not
  when it lies inside a whole closed curve one of the profile's holes
  lists (a hole loop listing a ring's inner circle and a smaller circle
  inside it: the even-odd rule took the smaller circle's disc for
  material again; mitcad#5073); where a
  numerically cut curve's pieces contradict the piece count the file gives, or
  it selects nothing, its outer
  loops select the regions whose outer loops share most of their curves.
  Curves meet within 2e-5 cm, and a cut that close to a curve's end is
  its end; where the cuts then give fewer pieces than the file counts,
  cuts down to 1 nm from an end are tried (mitcad#4035, `pieces_near_ends`
  in `profiles/curves.rs`: a projection ending on a nearly coincident
  projection 0.1 µm from its end, beside a sliver profile the extrusion
  takes too, cuts it there in the file; the record of the piece it makes
  was taken for one the curve no longer has, and the selection was not
  exact).
  Over both private corpora the history accepted the decoded regions for
  1509 of the 1532 settled extrusions that have the loops (most others
  are sets it cannot tell apart from them) and for all 97 settled
  revolutions. Those regions are tried first, before any ranking
  (`Candidate::first`), with the decoded extent; without a history they
  are the ones used. Checked against the item's own state, their
  definitions (the decoded extent, each choice of participants) are
  translated and tried on their own first, and the other sets below only
  when none of them gave the state (mitcad#181: probing the next states
  for those sets took 10–30 s an extrusion on bodies of thousands of
  faces, mostly in vain); they keep their order, and the others come in
  the order they would have had among all. If a later pattern or mirror
  may copy the extrusion, all definitions are translated together so an
  exact match still keeps alternatives for *Profiles a pattern or mirror
  needs*. This conservatively includes every later pattern and mirror:
  decoded body selections can also fall back to feature copies. The learning dump
  (`MITCAD_IMPORT_LEARN`) still gets all of them at once.
  An extrusion whose profiles come from several sketches (mitcad#3770: a
  cube's hinge slot cut in two bodies at once, one slot drawn in each of
  two sketches on one face) has a profile source per sketch; the decoder
  names the last source's sketch and lists the first source's loops, and
  writes each source's sketch with its loops as `_f3d_profile_sources`.
  Each sketch's loops select its regions as above; the curves that bound
  them together, each whole (`boundary_curves` in `features.rs`: the
  pieces that bound one selected region and no other, every piece of
  such a curve bounding the union; the region the edges of the sketch's
  face bound, whose pieces those edges cut, does not count), make one
  profile of curves
  (`profile_curves`, mitcad#3212), the named sketch's entry first, so
  that the extent and direction are measured on its plane. That
  definition is tried before the named sketch's regions alone; a curve
  that bounds the regions only along a part of it leaves the item to
  the regions of one sketch, as before. Then, as before the loops were
  read:
  1. regions whose material the next states change, found by probing a
     point inside each region (in its outline, not its holes:
     `Region::holes`) halfway along the extent on both sides
     (`Kernel::points_inside`); this also merges regions split by
     undecoded construction lines. Such a set, extruded to the side where
     the state changes it, is taken to make the state's change and is
     tried first (a cut deeper than the body removes less than its prism,
     so its prism would rank it behind smaller sets);
  2. sets of any number of regions whose area is within 5 % of the state's
     change over a distance extent's length (bounded subset-sum search,
     nearest six);
  3. subsets of the same count, ranked by how close their prism volume
     comes to the state's change.

  Not tried: a distance extrusion without taper whose prism holds less
  than the state adds or removes (overlaps only take from a prism; left
  out before the likeliest are chosen; the change from the file's state
  before the item where it is rebuilt, not from the replay's bodies, which
  may carry an earlier item's difference within the tolerance,
  mitcad#3108; since mitcad#2966 one whose prism can make either change
  is tried: the file's state may hold material the replay's earlier items
  already took away, which the file's change counts beside the item's own,
  `feasible_any`), and one limited to participants
  that include every body the same definition without them changes (same
  result).
- **Participants** of a join, cut or intersection: the decoded ones first
  when every one is found (all bodies when they are all the solids of the
  sketch's component), then all bodies; without decoded ones all bodies
  first, then the bodies of the sketch's component that the state
  changed (a cut in the file may leave bodies in its way alone).
- **Direction:** the decoded direction vector against the sketch's normal
  (one side through all: the stored vector points away from the
  extrusion; a vector oblique to the normal, along the normal: all 36
  such settled extrusions went that way, mitcad#104), else the decoder's
  ±1, then the other way. What the file does not decide (mitcad#104):
  a one-sided cut through all whose flag byte after the extent codes is
  0 goes against the stored vector in 15 of the 22 the history settled
  over both private corpora and along it in 7, and no byte of its record
  or its inputs, nor the side of the sketch plane where the bodies' volume
  lies (along it in 4, against it in 9 of those with the volume on the
  vector's side), nor the material just off the profile tells which;
  some distance extrusions (13 of about 1400 one-sided ones, most with a
  join or cut whose other side gives a state too) and 4 two-sided ones
  with equal or nearly equal sides likewise. The history settles those
  (the other way is the next definition); without a history the first
  is taken; **symmetric
  extents** (the decoded length first, then the other; without one, half
  the length each way first, then the whole length); **up to an object**
  (the decoded object first, towards the side of the sketch its point lies
  on, else by the stream's flag; then, and without a decoded object,
  planar faces parallel to the sketch, nearest first; a two-sided
  extrusion has an input slot for each side up to an object, decoded in
  order onto the sides the parameters `Side1Offset` and `Side2Offset`
  make extents up to an entity, each side up to its face or, where the
  replay lacks the face as it is, its plane, side one towards the side of
  the sketch its object lies on: mitcad#104), **revolve axes**
  (sketch lines and origin axes, ranked by Pappus' volume). A
  revolution's operation (join, cut, new body: the first `u32` after its
  root part, an extrusion's codes) and its axis
  when it is a sketch line (the axis input's curve ids, as a sweep's
  path names its curves; a line of another sketch too) are decoded
  (mitcad#96): the decoded axis comes first, the guessed ones after it;
  a revolution whose profiles, axis and extent are all decoded is tried
  first. Axes that are faces stay guesses.
- **Fillet and chamfer edges** the decoder did not find by their names
  (and after those it found, should they not give the state). Candidates
  are the replay's edges whose midpoints are off the next state's faces
  (`Kernel::boundary_distances`, seams left out; each body of the state
  is asked only about the points not on another's faces yet, those whose
  boxes hold the most first, and keeps its faces' projections and the
  distances found for later items; analytic faces are asked first, other
  faces project a point from the nearest point of a grid over them, and a
  point within 1e-5 mm of a face has its distance to it without a search
  of all faces), by more than 1e-4 of their length (at least 1e-4 mm),
  and by that much more than off the faces of the file's state before the
  item (mitcad#440: an edge as far off that state was not taken away by
  the item; its bodies but those the replay and the next state both have
  as they are). An edge between faces so nearly tangent that the item's
  dressup there would lie within that distance of its middle counts where
  its middle moved off by half that depth at least (such edges are looked
  for on the faces of the edges found). An edge is assigned to an edge set
  when a rounding or bevel of the set's size fits: the points where it
  would meet the edge's two faces (projected onto them) and the middle of
  its cross section (convex or concave by the side of the nearer of the
  edge's faces a point just off the edge lies on; the solid classifier
  where that does not tell) lie on the state's faces (within 5 % of the
  size and 1e-3 mm), and the edge's
  midpoint is as far from the state as that size leaves at its corner
  angle (within 10 %). Edges between faces that meet tangentially are
  no dressup's. Tried in order: first, where there are such edges, all
  those edges with the concave ones whose dressup the state has at any
  distance (a rounding of a concave edge whose face beside it is a strip
  narrower than the ball rolls on the strip's far edge and leaves the
  edge much nearer the state than the ball's depth: a fin's side strips,
  mitcad#1388); all those edges at once; one tangent
  chain after another (sets and edges in order); those edges with the
  gone edges that continue them tangentially (a rounding that ends where
  its edge runs on tangentially takes the next edge's middle away too,
  and MitCad's fillet follows the chain: also where a third sharp edge
  meets the vertex, at which OCCT's own chain stops, mitcad#224,
  `reference/dress-ups.md`, fillet); the edges whose dressup the
  state has whatever their distance, with their continuations; then
  looser guesses (the edges at that distance, all, the largest group at
  one distance). A definition refused because it holds only a part of a
  tangent chain does not rule out the definitions with more edges. Nor
  does one refused because its bevel is wider than the face beside its
  edge and meets no face beyond it rule out the definition with every edge
  whose dressup the state has (`failed_edges.rs`, mitcad#6219: a shaft's
  end bevelled deeper than the flat in it has one bevel on the rim's arcs
  on both sides of the flat, and the file names one of them).
  The next four states are looked at; for an item whose state
  is known, one at a time (`Guesses`): the edges found by their names
  first, then its own state's guesses, the next state's only when those
  gave no state, in the same order as all at once (finding the edges a
  state lost takes seconds on large bodies, and the item's own state or
  the names usually give it). Once the item's own state lost edges of the
  replay, the later states are not looked at (mitcad#181): their guesses
  add only edges the item's state did not lose, which no definition that
  gives that state rounds, or the same edges again (a fillet of a design at
  the time limit found the same 32 edges in three later states, 13 s).
  - A rounding or bevel that removes a neighbouring face exactly (full
    round, chamfer as wide as a step), which OCCT cannot build, is built
    1e-3 smaller (`geometry/src/dressup.cpp`). Its body then differs
    from the file's by about 1e-6 to 1e-4 of its volume, and so do the
    final bodies
    built on it: most final bodies that are close but not exact come from
    such dressups.
  - A result BRepCheck rejects is repaired by shape healing when the
    repair keeps the volume (OCCT turns some roundings on stored bodies
    inside out). A result it rejects only on faces of the stored body that
    were invalid already, away from the rounding, is taken as it is
    (mitcad#107).
  - Where OCCT's rounding fails at the size asked, it is tried again on
    the body with the pieces of its edges merged (stored circles in two
    arcs), then with tighter tolerances of OCCT's fillet (knife edges),
    then with the strips narrower than the import's tolerance (0.01) at
    the selected edges' vertices collapsed into edges (mitcad#299), before
    the retries below (mitcad#107).
  - A rounding or bevel of a whole circle that runs over a neighbouring
    face (the rim of a hole near a side), which OCCT stops at, is built
    as a ring about the circle's axis when both faces are planes,
    cylinders or cones on it ([fillet](../../model-api/src/reference/dress-ups.md#fillet)).
- **Combine** target and tools, when the decoded ones are not found: the
  bodies the next state changed (a body with a stored body's measures
  counts as unchanged even where its faces are split otherwise), the
  decoded operation first. A join or intersection that consumes its tools
  gives the same solid whichever of its bodies is the target: once one
  gave bodies the history rejects, the same combine with another target
  is not built (mitcad#181). On bodies that carry an earlier item's
  approximation (*Matching rules*) only the decoded combine is tried; its
  guesses come in the try on the state before it exactly, where they are
  as good: on the near-coincident faces of such bodies each boolean took
  10–15 s, on the state's 0.2 s (two combines of a design took a minute
  each; where the bodies cannot be brought to that state, the guesses are
  tried on the bodies as they are after all).
- **Split bodies** the tool does not divide: the file's split leaves such
  a selected body as it is, MitCad's fails, so each body alone is tried
  after the decoded set (mitcad#96).
- **Replace face's replaced faces** (dumps do not record them): faces of a
  body the next state changed none of whose interior points
  (`Kernel::face_points`, up to nine) lie on the state's faces (1e-3 mm);
  neighbours that extend or shorten keep some. They are listed without the
  tangent chain, and the result is matched within 0.5 % (MitCad's own
  conventions for curved faces and targets). The target comes from the
  dump.
- **Holes** whose item's through-all flag is set while the file keeps a
  depth for them (`_f3d_through_all`: a byte after the root part, the
  second in class version 4 and the sixth in version 7; seen in two
  designs only, so a lead, mitcad#96): through all first, as a guess the
  history checks, then the depth.
- **Holes** without decoded inputs: each piece of material the state
  removes is a hole along its cylinder's axis, starting at the plane of a
  planar face across the axis at either end of the piece (where the axis
  meets it); simple, counterbore or countersink by the sizes the item has;
  to its depth or through all. The removed material is the replayed body
  minus the state's, cut only where the two differ (mitcad#85,
  `removed.rs`, `Kernel::removed_material`): around the faces of the
  state farther than 0.1 mm from the replay's faces (a hole's walls) and
  the replay's faces with every point that far from the state's. Both
  bodies are cut down to boxes around those faces first. The two are near
  copies (a replay's free-form faces lie up to 0.07 mm from the stored
  ones in the `.ipt` test parts), and a boolean of the whole bodies
  intersects every such pair of faces: minutes for one hole, often with a
  wrong result. `MITCAD_NO_REMOVED_REGIONS=1` cuts the whole bodies (for
  comparisons).
- **Patterns** without decoded inputs: copies of one of the last six
  extrusions about the decoded axis (else the line the axis' direction
  input stores, `_f3d_axis`, mitcad#96, then the origin axes; else the
  origin axes), as many as the
  decoded quantities (else as the state's volume change asks for); the
  extrusion and quantity whose copies come closest to the change first;
  computed `adjust`, then, for an extrusion up to an object, `identical`
  (same result by distances). A rectangular pattern whose item stores
  objects but no directions (the oldest item version, mitcad#74) copies
  the decoded features. Its first direction is guessed along each origin
  axis, the second across it towards another origin axis at 90° (first),
  60° and 120° (a hexagonal lattice: a plate of hexagonal holes with even
  walls), each with both directions symmetric too. For a cut, a copy
  changes the bodies only where its centre (the centre of the material
  the extrusion removed, from its history states) lies in the replay's
  material, so the copies counted there make the change ranked against
  the state's: the copies of a large pattern over a round plate are
  mostly off it, and a lattice of the wrong angle puts fewer on it.
- **Copies of features** act only on the bodies the original feature
  changed where it has no participants (`original_bodies`, mitcad#74): a
  pattern of a hole in a plate leaves a disc of another extrusion that
  its copies reach as it is.
- **Profiles a pattern or mirror needs.** Several sets of regions can give
  an extrusion's state exactly (regions in material a cut already
  removed, or a join adds to), but not the same copies. An extrusion that
  gave its state exactly keeps up to four definitions ranked after the
  one taken. When a pattern or mirror of features gives no state, each
  extrusion it copies is given those definitions in turn, kept only where
  the bodies stay exactly as they are (the extrusion and the items after
  it give their states), and the pattern's candidates of it are tried
  again (at most eight such edits per item). The extrusion's note says
  which pattern chose its profiles.
- **Pattern and mirror objects** decoded as features with fillets and
  chamfers among them (mitcad#105): without them, as before (the copies
  of the other features carry them where those made the edges they
  round), then with them, where every one of them came in parametric (all
  the features made for each, one per tangent chain where the import split
  it), so that the pattern repeats them on its copies (`reference/solid-features.md`,
  *Fillets and chamfers among the features*; the report's note says so).
  A selection of fillets and chamfers alone is always taken with every
  feature the import made for each (mitcad#4761): the definition of the
  first feature of a fillet split by tangent chain alone, which copied one
  chain of the file's one item, is no longer made.
  Where the history checks the item, the definitions with them come
  last, after the history's guesses too: repeating roundings on tens of
  copies of a large body takes tens of seconds, and most such items'
  states do not need it (a design at the time limit lost items to them
  otherwise); without a history, with them first. Where the file's compute
  option is optimized (read from the pattern's data object, above) the
  definition with them copies the faces the features made instead of
  rounding at each copy (`reference/solid-features.md`, *Optimized copies of the faces*):
  the pattern of a pin and its two roundings on 14 × 77 copies, which
  OCCT's rounding failed on at copy 133 to 146 (71 s to fail), is replayed
  in 7 s and matches the file's state to 2e-5 in volume (14 copies where
  the support under the pin's foot ends at an opening's edge differ by
  15 mm³, the file keeping a little more of them than the copies' own
  faces give; 3 faces). A fillet or chamfer rolled back in the file (after
  its timeline marker, taken without a history state to check it) counts
  as come in parametric here too (mitcad#4026): a rolled-back circular
  pattern of a hole and its rounding repeats the rounding on its copies,
  its inputs read, where it came in with the hole alone before (inputs
  inferred; the repeating: `patterns_of_features_with_a_chamfer_repeat_it_on_the_copies`).
  A suppressed one does not: a later pattern that is not suppressed would
  get it among its objects. A circular
  pattern whose axis entity (a face, an edge) is not found in the replay
  turns about the line its direction input stores (a construction
  axis' stores its direction times its length); a construction axis that
  was not imported is that line too. A mirror's `combine` is decoded
  (none of the bodies it makes is new: after its first two references
  `u32 0 | u32 n | n` body records), the other way after it as a guess.
- **Mirrors** without decoded inputs: sets of up to four preceding
  features whose changes in the history add up to the state's change.
  Bodies the state has twins of become new bodies; a body is joined with
  its image where the state has a body of twice its volume; else each
  body. The plane is the decoded one, else the origin planes and planes
  through the bodies' and images' centres (as a planar face on them when
  there is one). A body joined with its image is symmetric about the
  plane and holds the body: it is tried only where the state has a new
  body of between the body's volume and twice it whose centre lies on
  the plane (mitcad#88; the join of a nearly symmetric body with its
  image was the slowest guess, 119 s in an `.ipt` test part, and a mirror
  of a hole can never be one). The join itself works only where the image
  differs from the body (`Kernel::join_near_copy`, `reference/solid-features.md`,
  *mirror*).

## Grid-unit designs: pastes, aligns, counts and start faces (mitcad#641)

A design driven by grid-cell counts (`b35176e6`: a base, a frame, a chute
of stacked rings and a catch, every size a count of 28 mm cells) came in
with 11 of its 27 items falling back: base features stood in for the
frame, the catch and the chute's rings, so a change of the grid parameters
reached little of the design. Each cause and its fix, all general:

- **Pastes and derives keep their bodies in a base feature.** A paste of
  bodies (`CopyPasteBodies`) and a derive from another design
  (`ExternalDerived`, the base class of `DerivedContext`) list a base
  feature among their sub-features, which holds the bodies they bring and
  carries the operation they made (the item's own result number is -1).
  The decoder gives such an item that operation (`_f3d.made_result_no`, as
  for a component made from bodies), and a body record whose producer is
  such a base feature names the item as its producer
  (`build/producers.rs`): the paste's source body, the combine's target
  and tools and the moved body of a later move resolved, where before none
  of them did ("its source bodies were not decoded").
- **A pattern of a paste** names the paste's base feature (an entity
  input whose target is the sub-feature): it stands for the paste, and a
  pattern or mirror of an item that only brings bodies (a paste, a base
  feature, a derive) copies the bodies it brought (`ops.rs`,
  `brings_bodies`).
- **Aligns** (`AlignFeature`, class `359F7902`) keep the bodies they move
  (a body input) and the motion they made (a move's rigid matrix): they
  come in as moves by that matrix. The geometry they align (key points,
  directions and frames of faces) is not decoded, so the move does not
  follow it; its inputs count as inferred.
- **A derive of another design** that the file does not hold is static in
  the source too: like the file's own base feature, a base feature of the
  bodies the file stores for it is its translation (mitcad#3993: the
  item is parametric and read where those bodies alone come in from its
  state; nothing of this design drives them), and the report says why.
- **A cut and paste from another design** (mitcad#4045): a
  `CutPasteBodies` item whose bodies were cut from another design names
  bodies to cut that this design never had, or none at all (the file's
  own records of it say the body is missing and that the item is solved
  from the geometry the file stores). Its history state adds two equal
  bodies for each body cut: the body cut as the history keeps it, which
  no body record of the design names, and the body pasted, which a body
  record keeps. The
  bodies cut leave the states from the item's on (as for a cut whose body
  the design no longer holds, mitcad#3318), and the base feature of the
  bodies pasted, as the file stores them, is the item's translation
  (parametric, read), as for a derive of a design the file does not hold
  (`Importer::retire_cut_from_elsewhere` in `ops.rs`).
- **Pattern counts** are read from their parameters (`countU`, `CountV`;
  every pattern of the corpora has them), not from the integer the item
  stores: a count such as `ChuteElements = round(ChuteExtent /
  ChuteElementHeight)` stays an expression.
- **A pattern along an origin axis stored against it**: the file stores a
  rectangular pattern's direction vector too; where it points against
  the origin axis it names (the chute's rings: Z with (0, 0, -1) and a
  negative distance, the copies going up), the distance is negated
  (`-(d177)`), so that the copies go the file's way and follow the
  parameter.
- **An extrusion from a face**: a start face's selection takes the place
  of the first byte after the extrusion's root part (class version 8), so
  every field after it was read 10 bytes early (the operation 0, the
  extents nonsense). It is read as `FromEntityStartDefinition` with the
  face and its `ProfileOffset`, which the face profiles' extrusions use
  too. The two bytes after the selection are 0 and 1 after a face, 0 and
  0 after a construction plane (mitcad#1904: such a cut read as an
  unknown operation came in as the file's bodies, which replaced its body
  after every earlier feature, so an edit before it changed nothing); the
  selection is taken where they are 0 and 0 or 1 and the operation's code
  after them is a known one. A curved start face (text engraved into a cylinder's side,
  mitcad#1848) replays as the extrusion from that face: the profile
  projected onto it along the extrusion's direction, each side its
  distance from there; before, the kernel refused a face that is not
  planar and the extrusion fell back to the file's bodies.
- **Sweep paths of a body's edges** whose ends meet within the model's
  chain tolerance (1e-6 of the path's size) but not within 1e-7 (the
  curves of edges of a face extruded from a sketch whose solve placed
  its curves within its tolerance) share one vertex
  (`geometry/src/spine.cpp`, `path_wire`); before, the sweep failed with
  "does not join the curve before it".

Recomputing with the grid parameters changed needed the model to follow
as well:

- **The sketch's origin point is fixed.** Every sketch's first point is
  its origin point (flag bytes 3 and 5 set, on exactly one point a sketch
  in the 40 designs looked at); it came in as a free point, so a sketch
  tied to the origin slid when a dimension changed (the base's corner
  left the origin by 13 mm). The decoder sets `isFixed`.
- **Offsets keep their side** (`sketch/offset.rs`, `seed`): an offset
  made by constraints starts each solve with each result where the offset
  of its source curve is now (a chain joined at coincident ends, as the
  import's offsets of offsets are, by where its ends meet); before, a
  linked projection that moved by more than the distance (28 mm against
  2 mm and 0.2 mm) left the stale offsets on the other side, where the
  solver kept them, and the slot's thin cut failed. A corner two results
  share takes where their offset lines cross, or where an offset line
  crosses an offset arc's circle, or two offset arcs' circles cross, and
  an arc's free ends take its source's angles, so an offset already in
  place (as imported) starts where the file has it: a first version put a
  line-arc corner in the middle of the two ends, and a bearing design's
  sketch (5ac5d0be, a non-tangent corner) then no longer solved with its
  projections; a second kept an arc's ends at its own stale angles, and
  the grid design's sketches then lost edges when a grid cell was added.
- **A face as the profile**: an extrusion of one face the decoder found in
  its profile, by a distance from the face, is MitCad's extrusion of that
  face (`profile_face`, mitcad#535), tried before a sketch on the face with
  its boundary projected. The face follows the model as the file's face
  profile does; the projected boundary of the chute's end face did not
  follow when a parameter moved its edges by a grid cell ("its curves no
  longer match the source's"), so the ring on it kept its old size.

- **Tangent corners of offsets are held where the curves touch**
  (mitcad#890, mitcad#891; `sketch/offset.rs`, `tangent_corners`). The
  frame's outlines are offsets of offsets of its projected edges (2 mm,
  0.2 mm and 3 mm in), each corner a line going on tangentially into an
  arc. A result line and arc held only by their own constraints (parallel
  at the distance, about the source's centre) fixed their shared corner to
  the second order: the solve left it 2e-5 mm along the line from where
  the line touches the arc (the square root of its 1.6e-11 mm rounding), so
  the extruded outlines turned by about 1.6e-6 rad at every corner. Three
  cells wider, that lost the slot's projections (their source no longer
  came back curve for curve), the two pieces of the frame's start face
  swapped their `#0` and `#1` (pieces are numbered by their centres rounded
  to a nanometre; both lie on the frame's middle in x, so the turns decided
  their order) and the chamfers lost their edges; on a chute four cells deep and high, the
  sweep cut along the turned corners (its path the extruded outline's
  edges, its profile's inner part lying on the chute's inner wall) left
  the material of that part as four rings of their own instead of
  removing it. The solve now holds each such corner
  where the curves touch, the sketch counts it as fixed (dof 44 → 8 for
  the frame's slot sketch), and the outline is exact (turns of 1e-15 rad).

With these, the design recomputes without an error with each of `BaseX`,
`DepthY` and `BaseZ` raised by a cell and with all three: the frame and
the catch one cell wider and deeper, the chute one cell taller with two
rings more (the test `f3d.corpus_parameters`, `tools/cli/f3d-parameters.cmake`;
the boxes are derived from the design's expressions, as no reference export
of the change exists yet). Also `BaseX` three cells more, on the design as
imported and on a square chute (`BaseZ` and `DepthY` 4), and back: the
three bodies only, no warning the import did not give, and the volumes
grow by the same amount for each cell (frame 9987.04 mm³, chute
6044.70 mm³, catch 16599.52 mm³ from `BaseX` 4 to 8).

## A pattern's decoded definition behind the history's guesses, and an extrusion from a face up to another (mitcad#3769)

A reported spring generator (three springs in components of their own, and
text plates showing their travel) came in with two items falling back to
the file's bodies. Both causes were general:

- **A pattern's decoded definition never tried.** A rectangular pattern
  of an extrusion along the Y origin axis, its stored vector (0, -1, 0) and
  its spacing negative (`-d276`), decodes to the extrusion, the axis and
  the negated distance (`-(d245)`, *Grid-unit designs*), but its distance
  type, symmetry and compute option are not all read, so the definition is
  not ranked first. The history also guesses copies of the last
  extrusions along each origin axis (`guessed_copies`), each with the
  volume it adds; 21 of them came within the history's change (copies of
  four extrusions, both computes), and the ranking puts every definition
  without a predicted change after such guesses and keeps 20 (`rank`,
  `max_candidates`). The decoded definition, the only one going the file's
  way (the guesses along Y take the distance as it is and reach no body),
  was cut. Now a pattern's decoded definition takes the prediction of the
  history's guess that copies the same objects (`ops.rs`,
  `predicted_as_guessed`): it ranks with that guess, before it, and is
  read.
- **An extrusion from a face up to another face had no length.** An
  extrusion that starts on a selected face (the start byte 2,
  *Grid-unit designs*) refers to that face's input slot after its root
  part, and the slot has the role of a side up to an object (17) too and
  comes first among the item's slots. The side took the first such slot,
  so it ended on the face it starts on ("the target lies where the sweep
  starts"). The start face's slot is now left out of the sides' objects
  (`ExtentSlot::id`, `build.rs`, `extent_objects`): the text joined from
  a plate's top (z = 1.5 mm) goes up to the plane of another plate's text
  top (z = 2.1 mm), as the file's state after it (+29.5 and +30.6 mm³).

With both, the design imports with every item parametric and the replay's
bodies the file's (the test `cli.f3d_reported_spring_generator`, the unit
tests `an_extrusion_from_a_face_up_to_another_face_keeps_them_apart` and
`a_decoded_pattern_takes_the_prediction_of_its_objects_guess`).

| the spring generator | achieved / target |
|---|---|
| items parametric (of the 31 with geometry) | 31 / 31 (before: 29) |
| items falling back or partial | 0 / 0 (before: 2) |
| stored-body steps in the timeline | 1 / 0 (`Base1` after the first text extrusion, below) |
| parameter changes (+20 %) without a failed feature | LARGO, ALTO, SECCION, M3_RECORRIDO, d105, d247, d263, d268: 8 / 8; ANCHO: open (below) |

Raised by 20 %, LARGO lengthens the three springs (823.9 → 838.4,
886.9 → 909.3, 897.7 → 982.6 mm³) and moves the plates beyond them; ALTO
thickens the springs and the plates; SECCION and M3_RECORRIDO change the
springs. d105, d247, d263 and d268 are user parameters with constant
values that no dimension, feature or other parameter of the design uses:
raising them changes nothing, in the file too.

Left open:

- **`Base1` after the first text extrusion.** Its texts (the plates'
  "RECORRIDO", Impact font) lie on the file's faces within 0.01 mm but for
  three small corner faces at the letters' baseline (0.2 % of the new
  faces' area), up to 0.012 mm and 0.014 mm off on two plates (0.0086 mm
  on the third, the same text). The item's own check takes corner patches
  as the file's, but the bodies after it are paired with the file's by
  their largest distance (`retry.rs`, `geometric::body_distance`), so the
  two plates take the file's bodies. With `--geometric-tolerance 0.015`
  no stored-body step is left and ALTO then thickens all the plates; with
  the default the two plates keep the file's thickness. Needed: the
  letters' corners within 0.01 mm (the font's outlines against the
  file's), or corner patches counted in the pairing as in the item's own
  check (a policy for the owner).
- **ANCHO + 20 %** (the width) fails Extrude21 and three of Fillet3's
  roundings: the text sketch's plates come out with the length's and the
  width's plates swapped in height (y −21.5 → 40.8 and 39 → −25.8 mm), so
  the faces and edges they name are gone. Also so with `Base1` gone; the
  sketch's solve under the width change is not settled here. (Settled by
  mitcad#3819, next section: the plates were in place; the text boxes
  were not square.)
- **The plates' numbers** ("8 mm", "14 mm", "3 mm", "20 mm", "30 mm") are
  the travel, width and length parameters' values in the file (its text
  parameters); MitCad's sketch texts are fixed strings (`SketchText::text`,
  `core/sketch/src/lib.rs`), so a changed parameter does not change the
  number on its plate.

## Text boxes kept square, and texts drawn by another version of their font (mitcad#3819)

The spring generator of the previous section, its two open geometry items.

**A text box is a rectangle.** A text in a box is laid out in four
construction lines that the file ties to the text with its box constraint
(`TextBoxConstraint`). The import took that constraint for a tie between
the text and its frame only and left it out; but it also holds the four
lines square. The file's own constraints on a box are only what places it
(here one horizontal side, a corner on the plate's corner, a corner on the
plate's side, the box's half height from the plate's corner), so in the
import the corner the file leaves to the box was free. Raising the width
(ANCHO 20 → 24 mm) moved the plates as the file does (the plates were never
swapped: the width plate at y 34.8 to 46.8 mm, the length plate at −19.8 to
−31.8 mm), but the boxes' free corners stayed where they were stored (a box
corner at (19.986, −3.978) instead of (24, −4.8), another box's corner at
x 39.991 instead of 48), so the boxes went out of square: the width plate,
whose top side equals the first box's top side, stayed 20 mm wide, and the
second plate's text overhung its plate's left edge, so the letters cut the
plate's edges and Extrude21 and Fillet3's roundings lost the face and edges
they name. Now the box constraint comes in as the rectangle it keeps
(`sketch/text_box.rs`): the first side perpendicular to the next, the
opposite sides parallel, less what the file's constraints already fix (two
sides both horizontal or vertical, or parallel or perpendicular to each
other), for a box stored square (within 1e-6 of square). With it the boxes
follow their plates and ANCHO + 20 % rebuilds with no failed feature.
Tests: `a_text_box_follows_its_plate_square`
(a reduced fixture of a box tied to a plate whose width changes), the unit
tests of `text_box.rs`, `cli.f3d_reported_spring_generator` (ANCHO added).

**The stored-body step after the first text extrusion is the font's
version, not a conversion.** The three faces 0.012–0.014 mm off are on two
digits of the plates' numbers ("3" of "3 mm" and "8" of "8 mm", at their
upper right shoulder), not on "RECORRIDO". Both conversions of the glyph
outlines are exact: MitCad's text takes each quadratic piece of the
TrueType outline as an exact Bézier (`fonts.rs`, `text.rs`, `composite`),
and the file's letter bodies (its history's bodies after the extrusion)
hold the outlines as cubic B-splines of two or three spans joined at
double knots, the form an exact conversion of a run of quadratic pieces
takes; they have more such runs than the installed glyphs (28 against 12
on the "3"). The outlines themselves differ: the file's "3" and "8" have the installed
font's heights exactly (3.4651 and 3.4610 mm at a cap height of
3.333 mm) but are 1.6–1.7 µm wider, and laid on the installed glyphs (best
centred) they lie a median 0.0027 mm and at most 0.015–0.017 mm from them,
the most at the upper right shoulder. The installed font is the older
version of the same family (font revision 2.0, in the operating system's
core fonts package); the file was made with another version of it. No
conversion setting brings the corners within 0.01 mm: they need the file's
outlines (taken from its history's letter bodies, as the `.ipt` import
stores a text's glyphs, mitcad#416; the model uses stored outlines only
while the font is not installed), or the font version the file was made
with on the machine that imports it, or the corner patches counted in the
bodies' pairing as in the item's own check. Which of these is an owner's
decision; until then the step stays.

| the spring generator | achieved / target |
|---|---|
| items parametric (of the 31 with geometry) | 31 / 31 |
| stored-body steps in the timeline | 1 / 0 (`Base1`: the font version, above) |
| parameter changes (+20 %) without a failed feature | 9 / 9 (ANCHO now too) |
| text boxes held square | 10 / 10 (before: 0 / 10) |

With `Base1` in place, the two components whose bodies it holds keep the
file's plates under ANCHO + 20 % (337.9 → 337.3 and 337.5 → 336.9 mm³);
the middle component, replayed, widens (339.2 → 470.6 mm³).

## Joins that start on a face, older profiles and joins kept step by step (mitcad#3766)

A reported chain link of 23 items came in with nine items as the file's
bodies and a sketch partial. Each cause, the first point where the replay
left the file:

- **Extrusions of class version 6 that start on a face** (`f3d-decode`,
  `extrude_fields`). The start face's selection takes the place of the
  first of the two bytes after the root part in version 6 as in the later
  versions (mitcad#641), and one zero byte follows it where the later
  versions have two. The decoder looked for the selection in versions 7
  and later only, and read the operation two bytes after the root part,
  in the reference's id (codes 55, 56, 62, 68, 72, 76): seven joins came in
  without an operation, were tried as new bodies, which no state of the
  history has, and the combine after them found its target and tools
  apart.
- **The start face's slot is not a side's** (`f3d-design`,
  `extent_objects`). The face an extrusion starts on has an input slot of
  role 17, the item's first, as a side up to an object has; an extrusion
  that starts on one face and goes up to another went up to the face it
  starts on ("the target lies where the sweep starts"). The start's slot
  is left out (`ExtentSlot::id`, the section above, mitcad#3769), which
  needs the version 6 start read as above.
- **An offset of a projected line keeps its side** (`linked::resolve`).
  The side of a sketch offset is read on the file's source curve, left or
  right of its direction; for a chain of one curve, the model takes the
  direction from that curve. The projection of a linked line that runs
  against its edge turns the line, which put the offset on the other side,
  twice its distance from the file's (0.4 mm for 0.2 mm), and the sketch
  solved to no subset of its constraints. The side turns with the line.
- **A profile older than the sketch's last edit** (`profiles`, `bridges`).
  A line of the profile's loop was shortened after the extrusion was made:
  every record still names a curve the sketch has, but the pieces leave a
  gap where the cut-off part was, and the even-odd rule's ray, leaving
  through it, took a sliver of 0.052 mm² outside the loop for inside
  (0.078 mm³ over the extrusion's 1.5 mm). The gaps of such a loop are
  closed with lines before the rule is applied.
- **Pieces numbered before a later edit** (`profiles::readings`,
  mitcad#4545). A line running along another line of the profile's loop
  was lengthened after the extrusion was made: the file numbers both as
  cut into two pieces, the sketch now cuts the longer into three (its
  ends stick out of the loop) and the shorter not at all, so a record
  named a piece the curve no longer has and the selection, right as it
  was, counted as neither read nor inferred. Each record whose curve the
  cuts do not number as the file counts is now read as each piece of its
  curve or as none; where every reading that closes the loops selects
  the same regions (pieces lying on each other counted once), the
  selection is exact.
- **Deleted curves leave no geometry in the stream** (mitcad#4608). Where
  a profile's loop runs along curves deleted from the sketch after the
  extrusion was made, the design stream keeps nothing to read them from:
  their objects were deleted with them (no object with those ids, none
  carrying them as `crv_primary_id`, no reference to them), and their
  ids remain only in the extrusion's loop list and in the keys of its
  side face names (`SIDE_FACE_KEY` in the decoder's
  `build/side_faces.rs`), which hold ids and no geometry. Such a loop is
  closed with lines where the deleted curves were (mitcad#4267), and its
  selection stays inferred: nothing in the file says the gone curves were
  lines. (Seen on a lid whose outer loop names three deleted curves, one
  lying along a line of the loop, two cutting lines of it in two.)
- **A profile older than its sketch's linked curves** (the decoder's
  `build/profiles.rs`, `ids_by_ends`; mitcad#4210). The linked curves of a
  sketch were projected again after the extrusion was made: the new
  curves carry new ids, the old curves and their links are gone, and
  nothing in the design stream ties the old ids to the new ones (only the
  extrusion's loop list and its side face names keep the old ids). Half
  of the loop's records named no curve, so the profile was not mapped and
  its regions were chosen by probing the state. Such a record now gets the
  sketch curve that, with the curves the loop's other records name, closes
  the loop (ends within 1 µm), where one set of curves does; the records
  get the set's curves in the order they walk the loop, or, in a loop whose
  records do not follow it, the curves the other loops of the profile gave
  them. Where two sets close the loop, or none does, the records keep no
  curve.
- **A curve drawn again in a loop whose other curves are cut** (the
  import's `profiles.rs`, `remade`; mitcad#5083). The decoder's mapping by
  the loop's ends takes loops of whole curves only, so a record of an arc
  the sketch drew anew (a cap's quarter circle, its strip lengthened after
  the extrusion was made) kept no curve where the loop's wall line is cut
  in two by the strip's end; the loop was closed with a straight line and
  the selection, right as it was, counted as inferred. A loop with one
  such record of a whole curve, whose other pieces leave one gap, now
  takes the one whole curve of the sketch (no construction curve, none
  the loop names) that runs from one end of the gap to the other (ends
  within 1 µm); its selection is exact. Where two curves do, or none, the
  gap is closed with a line as before.
- **A band whose outer loop and hole lost the same side** (the import's
  `profiles.rs`, `curves::joins`; mitcad#4220). An extrusion of the band
  between eight linked arcs and their 1 mm offset, whose sketch was edited
  after: the offset now has four of the arcs as sources, and the other four
  arcs were projected again under new ids. The loop list still names the
  eight offset curves and the eight old arcs; no set of the sketch's curves
  closes either loop, so what is left of each is one open chain (four
  offset curves, four arcs), and the selection was not exact. The file's
  stored state after the extrusion is the band between the two chains: the
  regions inside it, the region one join passes through that lies
  97 % inside, not the one at the other end that lies 5 % inside. The side
  face names of the item's health object do not settle it: names given
  once stay (sixteen from the first computation, seven later ones, one of
  a curve the sketch no longer has), so they do not tell which faces the
  last computation made. Such chains are now joined: each chain's last
  point to the other's first, where each is the other's nearest, each
  chain walked its loop's way (outer counter-clockwise, hole clockwise, by
  the records' `reversed`), no join crossing a curve of the profile; the
  regions inside the joined loop are selected exactly.
- **A linked circle opened since** (the import's `profiles.rs`,
  `opened_circles`; mitcad#6282). A cut's profile is the lens between two
  circles of 7 mm, 5 mm apart: piece 2 of 2 of the sketch's circle and
  piece 1 of 2 of a hole's projected rim. A second hole has opened that
  rim since, so its projection is an arc now, open inside the lens, which
  the first circle cuts into three pieces. The arc starts at its opening
  and the circle it was at its own start, so piece 1 of the arc is another
  stretch, and the reading that closed the loop ran round the rim's far
  side: the cut took 45.84 mm³ where the file's takes 3.44. A linked arc
  whose records count it otherwise than the loop's curves cut it is now
  read as its whole circle, where with it every record of the loop has the
  file's count by the loop's own curves and the pieces close. So it is where
  the loop closes by the arc's own pieces (the rim's far side being piece
  2 of the arc as the near one is of the circle), unless the profile's or
  the sketch's curves cut the arc into the file's count. The sketch
  has no boundary at the arc's opening, so the region the opening runs
  through (here the lens with the second hole, where nothing is left to
  cut) is taken with those inside the loop; the original application's
  records of the item name that region. The selection is inferred.
- **A loop whose curves moved off its circle** (the import's
  `profiles.rs`, `curves::closed_apart`; mitcad#5059). A sketch on a
  plate's face draws two circles, each tangent to the two projected lines
  of a pointed tip of the plate, whose point a rounding of 0.586 mm made
  an arc; two lines of a notch cross each circle. The extrusion's loops
  name, per circle, its piece 2 of 2 (or 1 of 2) and the tip's arc
  whole: when the profile was made they met at two points, and a later
  change of the model left each arc 0.04 mm off its circle. The original
  application builds the circles' insides (four regions beside and in
  the notches; the history's volume change 4.9273 mm³ is two circles of
  2.3200 mm² over 1.0 mm above the plate and their notch parts over the
  plate's 0.4 mm). Nothing cuts a circle into the file's count now, so
  the circle stood in whole beside its open arc, and the even-odd rule's
  ray from the sliver between them crossed the arc once on one side of
  the design (not on the other, where the ray missed the arc): the
  extrusion took one sliver of 0.0848 mm² too, 0.0848 mm³ and 0.11 mm
  past the file's state, and fell back. A loop that names a circle the
  file counts in pieces and nothing cuts now, whose other curves meet
  the circle nowhere, is now the circle alone; the selection is
  inferred.
- **A join of several bodies kept step by step** (`history::without_merged`,
  `state_change`). A thin join (−0.1 mm) of three bodies: the history's
  state keeps the step that joined two of them with the tool (a new body)
  beside the result that joined that step with the third (another new
  body), and the merged bodies as they were. The design does not have the
  step, as it does not have a merged body: it is left out where a new body
  of the state that the candidate's result has holds it and at least one
  more of the bodies the join took, and the step itself holds at least one
  of them. Before that, the bound of an extrusion's change (`feasible_any`)
  lets such a join take in the bodies it took besides those the state keeps
  unchanged, where the state has two new bodies or more.

A parameter change found one more (`sketch/project.rs`, `follow_steps`):
the link's length moves its pin 2.4 mm, and with it the two projected edges
a later sketch's triangle stands on. The sketch solves a projection's move
in steps (mitcad#1047), a tenth of its extent each, here 1.2 mm; the
triangle's corner held 0.5 mm from a projected line's start by an aligned
distance, which has no side, came out before the start, off the line, and
the cut lost its profile. A step now also moves less than half the
shortest such distance in the sketch.

Left open then: a rounding of five edges of 0.5 mm after the joins. The
kernel rounded them on the file's state before it, not on the replay's,
whose solid has the same volume (within 1.5e-9), area and faces (29).
Settled by mitcad#3887, below.

## A rounding along a knife edge between a plane and a cylinder (mitcad#3887)

The chain link's rounding of five edges (0.5 mm, item 9) fell back: the
kernel rounded them on the file's state before the item and not on the
replay's body, which measures as that state (volume within 1.5e-9, area,
29 faces, the same edges but a hole's seam, every face within 1e-4 mm).
The first point where the replay leaves the file is not an earlier item:
the bodies agree. Rounded one at a time on the replay's body (its BRep
imported as a body of its own, `mitcad-cli import`), four of the five edges
round as on the file's state; the fifth fails alone, and with it the five
together. That edge is a knife edge: the link's top, a plane, meets the
concave cylinder of the pocket the next link's pin turns in tangentially,
along a line of the cylinder (0 degrees, the material between them a wedge
that thins to nothing). The file's rounding cuts the wedge off where it is
two radii thick (1.187 mm3 over the edge's 1.7 mm).

Neither face tolerances (0 on the faces the joins merged, 1e-4 or 1e-7 on
the file's), the faces' continuity codes, the located sub-shapes of the
joins, a round trip through STEP, the plane's height (made exactly
tangent, 1e-11 under or over), the cylinder's axis (moved onto the edge's
line), the plane's reference direction, a mirror image of the body nor the
edge's direction changed it. In DRAW, with the port's chain: the file's
state rounds valid, the replay's body gives an invalid shape larger than
the body (459.08 mm3 for 432.50). The kernel computes a plane and a
cylinder whose axis lies parallel to the plane analytically
(`ChFiKPart_MakeFillet`), from the plane and the cylinder each offset by
the radius: two lines of centres, one on either side of the edge, as far
from it as each other at a knife edge (3.08 mm here). It took the one
nearer to the spine's start, which along a knife edge is the coordinates'
noise: the replay's cylinder axis lies 9.5e-13 mm off the edge, the file's
on it, and the replay's noise chose the side where the pocket is empty.
The OCCT port's patch 3887 takes, of two such lines, the one whose contact
with the cylinder lies on the cylinder's face
([fillet-knife-edge-1770.md](../../../third_party/vcpkg-ports/docs/fillet-knife-edge-1770.md#3887-chfi3d-knife-edge-plane-cylinder-ball-on-the-faces-side));
the rounding is then parametric.

With the rounding parametric, the join of the link with its mirror image
(item 18), which had run on the file's stored body the rounding's
fallback put there, runs on the replay's own body and falls back ("the
target and the tool bodies do not intersect"): the mirrored copy of the
replay's body is not valid (its boss cylinder's wire does not close), while
the body itself, and the file's state mirrored the same way, are. Every
mirror of that body fails so (in DRAW too), already before the rounding; a
moved or turned copy does not. (The boss's bottom arcs are located copies
of its top circle's edge pieces, as a prism makes its end; that was taken
for the cause here, but the mirrored copy places them right: see
mitcad#3897 below.) Left to mitcad#3897; the import stays at 22
of 23 items parametric. The five named sizes raised by 20 % rebuild with
no failed feature, and three of them now change the body (internal_width
1201.06 to 1217.82 mm3, link_length to 1123.05, clearance to 1201.25);
internal_height leaves three bodies, the stored join no longer joining the
changed parts, and min_radius_curve changes nothing.

## A mirrored copy walked from the other end (mitcad#3897)

The join of the chain link with its mirror image (Combine1, item 18) fell
back because the mirrored copy of the replay's link was not valid: OCCT's
checker refused the copy's boss face (`BRepCheck_UnorientableShape`, its
wire `BRepCheck_NotClosed`). The copy's geometry and topology are right:
every edge's ends in the face's parameters are those of the original
(mirrored), the located bottom arcs land where they should, the face is
the original face turned over. The original face merely given the reversed
orientation is refused the same way, and the copy given the forward one
passes: the checker's verdict depends only on the direction it walks.

That boss is notched by a plane whose ellipse meets the boss's rim at one
point, tangent to it, and its side faces were merged into one: the face's
wire passes that point twice and runs up and down the cylinder's seam, two
loops touching at that point and, across the seam, at the seam's top
vertex. The checker's orientation walk and `BRepTools_WireExplorer` begin
at the start of the wire's first edge and take, at a vertex passed twice,
the turn that keeps the face on their side, which closes the loop they are
in. The original's walk began at the touching point and passed to the
second loop there; the mirror turns the face over, the copy kept the edges'
order, so its walk began at the other end of the same edge, the seam's top
vertex, closed the first loop there and found only the seam's other side
left, a whole period away. The OCCT port's patch 3897 gives the new copy of
each wire of a face the modifier turns over its edges in the reverse order,
so the copy is walked as the original is
([mirror-copy-wire-order-3897.md](../../../third_party/vcpkg-ports/docs/mirror-copy-wire-order-3897.md)).

With it the link mirrored in any plane is valid, Combine1 joins on the
replay's own bodies, and the import is 23 of 23 items parametric, none
partial or falling back; the link is one body of 1201.058 mm3, as the
file's. The five named sizes raised by 20 % rebuild with no failed feature
and one body: internal_width 1258.28 mm3 (the box 20.8 mm wide for 18.4),
internal_height 1313.68 (10.9 mm high for 9.5), link_length 1340.97,
clearance 1201.40 (18.48 wide); some extrusions warn that a region was
found again after the sketch's change. min_radius_curve drives no geometry:
no dimension or parameter of the design uses it.

Left: the import still ends in a stored-bodies step, which takes out one
replayed body the file does not store, the mirrored link Combine1 keeps as
its tool (the file's Combine1 keeps its tools, and its state after the join
lists that body, but the file's final design does not).

## Texts drawn with the file's own letters (mitcad#3875)

The spring generator's last stored-body step, `Base1` after the first text
extrusion
([mitcad#3819's section](#text-boxes-kept-square-and-texts-drawn-by-another-version-of-their-font-mitcad3819)):
two digits of the plates' numbers are drawn by another version of their
font than the installed one, up to 0.015 mm apart. A `.f3d` text keeps no glyph outlines, but the file's history does:
the state after the extrusion holds the letters as edges in the plane the
extrusion starts in (their footprint on the face they stand on) and in the
plane of their tops. The import now takes them from there
(`sketch/own_glyphs.rs`), when the extrusion of a text's profiles
(`_f3d_text_profiles`) is replayed, so that the face it starts from is in
the replay:

- the planes looked in are the sketch's, the start's (an offset, or the
  face the extrusion starts from, as the replay has it) and the start
  plus or minus each distance extent; the state's edges (by index,
  `Kernel::indexed_element`, each as the file has it) that lie in such a
  plane within 1e-6 mm are joined end to end into closed outlines; lines
  and polynomial B-splines of degree three at most come as exact Bézier
  pieces (Boehm's knot insertion);
- each contour of the text as the installed font lays it out must have
  exactly one outline within 2 % of the text's height (both ways, and by
  their extents), else the text is left as it is; when every one lies
  within the geometric tolerance, too;
- otherwise the outlines go into each character's glyph frame where the
  installed font places it (`text::glyph_frames`), in the installed
  contour's direction, with the installed advances and vertical metrics,
  as the text's own outlines (`glyphs.own`, used whether the font is
  installed or not); the text laid out from them must give the file's
  outlines within a tenth of the tolerance (a text centred by its letters'
  extent moves by half the difference of the extents);
- each of the file's edges keeps its pieces as one curve (`runs`), joined
  into one cubic B-spline in the layout, so the extrusion has the file's
  faces: without that the plates had 401 faces against the file's 313;
- the sketch is edited so (`Document::edit_sketch`) before the
  extrusion's definitions are evaluated; the item's note says how many
  texts took the file's letters.

On the spring generator the letters stand on the plates' tops, 1.5 mm off
the sketch's plane: in the sketch's plane lie only the plates' bottoms. Of
the ten plate texts, three lie beyond 0.01 mm (0.0128, 0.0143 and
0.0143 mm) and take the file's letters, two at the first text extrusion
and one at the second; the seven within the tolerance (0.0052 to
0.0096 mm) keep the installed font.

| the spring generator | achieved / target |
|---|---|
| items parametric (of the 31 with geometry) | 31 / 31 |
| items falling back or partial | 0 / 0 |
| stored-body steps in the timeline | 0 / 0 (before: 1, `Base1`) |
| replay against the stored design | matches (every body within 0.007 % of the file's volume, the file's face counts) |
| texts that take the file's letters | 3 / 3 of those beyond the tolerance (7 within it keep the installed font) |

Tests: the sketch unit tests `text_own_3875_tests.rs` (own outlines with
an installed font, glyph frames), the import's `own_glyphs_tests.rs` (a
reduced fixture of a plate number "38": B-spline splitting, outlines,
matching, the own outlines laid out again, a text on a path, the planes),
`cli.f3d_reported_spring_generator` (no stored-body step, the note, the
height change thickens every body).

## Scales of bodies (mitcad#3935)

A scale of bodies (`ScaleFeature`, class `D45FD6C4`, version 3) was a
class the decoder did not know: the item came in as the file's stored
bodies, and the stored bodies replaced the replay at its end. Its record
(`classes::SCALE`) holds, after its root part, the factor as a plain
number (0 for a scale along the axes), its key point input (the point it
scales about, `KEY_POINT`), the holder of its factor or, for a scale
along the axes, the three holders, and its body input slot; the item's
inputs before the tail are the holders, the slot, the body reference,
the entity reference and the key point.

- **Decoded** (`build.rs`, `Builder::scale_point`): the bodies by the body
  inputs (`inputEntities`); the point by the one entity reference among
  the inputs (`point`): a construction point's own point names that
  construction point, any other origin point the origin, a vertex or a
  sketch point as such; without one, the key point's place (cm) as a
  point of that position alone. The kind by the parameters' roles:
  `ScaleFactor` alone is a uniform scale (`isUniform`, `scaleFactor`),
  `ScaleX`, `ScaleY` and `ScaleZ` alone one along the axes (`xScale`,
  `yScale`, `zScale`); with both kinds or neither the kind stays
  undecoded and the item is not translated.
- **Replayed** (`ops.rs`, `ScaleFeature`): a `scale` feature of those
  bodies about the origin, the construction point's datum, the vertex or
  the sketch point, its factors the file's parameters; every input read.
  About a place alone it is a fixed point, its inputs inferred.

Tests: `scales_by_their_parameters_and_point` (`mitcad-f3d-design`,
synthetic streams: the kind by the roles, the point by the entity
reference, else the place), `a_scale_of_bodies_is_a_scale_feature`
(`mitcad-import`, the replay: uniform about the origin, along the axes
about a construction point, about a place alone), and
`cli.f3d_scale_<variant>` (`f3d-scale-test.cmake`: the reference models
of `MITCAD_F3D_MODELS` with a uniform scale about the origin, one along
the axes, and one about a construction point at a corner of the scaled
body, each fully parametric with its inputs read and the scaled body's
volume).

## Holes up to an object (mitcad#3960)

A hole whose extent goes up to an object (`OneSideToExtentDefinition`:
up to a construction plane, a face or a point) keeps that object as the
first input of its slot of role 5, where a hole through all keeps the
bodies. The decoder gave the extent's type only, and the replay, which
knew only the `.ipt` decoder's `ToEntityExtentDefinition`, fell back to
the stored bodies.

- **Decoded** (`build.rs`, `HoleFeature`): the slot's plane or face as
  the extent's `toEntity`, as the API names it: a face input as the face
  (or the faces at a vertex), an entity input as its plane or point
  (`Builder::entity_target`).
- **Replayed** (`ops.rs`, `hole_def`): a `to_object` extent: a
  construction plane as its feature (an origin plane by its name, else
  the plane fixed where the file has it), a face as the replay's face in
  its plane (as for `.ipt` holes), a point or a body as an extrusion's
  object. The hole's cylinder ends where its axis meets the object, its
  drill point beyond, as the file's history state has it.

Tests: `a_hole_up_to_a_construction_plane_ends_at_it` and, for a face,
`a_hole_up_to_a_face_ends_at_that_face` (`mitcad-import`, the replay of the
extent), the hole fields of `design_models` (`mitcad-f3d`, the decoded
object against the reference dumps' `toEntity`), and
`cli.f3d_hole_to_object` (`f3d-hole-to-object-test.cmake`: the reference
model of `MITCAD_F3D_MODELS` with a hole from a block's top down to a
construction plane, fully parametric with its inputs read and the
file's volume).

## Rolled-back fillets of a design without history, by their stored edge curves (mitcad#3987)

A design saved with its timeline marker early and kept without ASM history
(no history state at all) leaves the decoder no state in which to find the
edges of a fillet or chamfer after the marker by their names: the input has
no middle point, length or ends (`found`: no ASM history of its component
holds a state before it), and the matcher stopped at `decoder_unresolved`,
so such items came in as placeholders. Each edge input still stores the
curve of its edge as the input saw it (`_f3d.curves`, [*Stored edge
curves*](f3d-learning.md#stored-edge-curves-mitcad306)), which is the edge
of the body just before the item: the body the replay builds for it.

- **Replayed** (`refs.rs`, `by_stored_curve`): where an input has neither
  a middle nor a length, the decoder had no state to look for it in (its
  `found` is one of the notes `inputs::found_in_no_state` names: no ASM
  history holds the item's state, or a state before a suppressed or
  rolled-back item, or the item has none; an edge looked for in a state
  and not found there, such as one the file no longer has, keeps its
  reason) and the input stores exactly one curve that decodes, its
  fingerprint takes the curve's ends, the point where the curve's parameter
  is half (half way round a bounded or full `Arc3D`, a `NurbsCurve3D`'s
  middle as the decoder gives an edge's it found) and its length (exact for
  a line or an arc, sampled for a spline or an ellipse), and the edge is
  found as one found by its middle and length (`dressup_edge_match`, also
  the pieces of one edge, `dressup_edge_parts`): the same uniqueness and
  tolerance rules, so an edge that is ambiguous in the replay or missing
  there stays a placeholder with that reason. The curve's tangent at its
  middle tells a circle's plane only; whether the stored curve runs the way
  the edge does in the file is not known, so no side of a two-distance
  chamfer or asymmetric fillet is read from it (those sides stay
  `unknown`). An input with no curve, or with several, keeps
  `decoder_unresolved`. The inputs count as read
  (`named_edges_read`).

Tests: `a_revolutions_circle_the_decoder_found_in_no_state_is_found_by_its_stored_curve`
(`mitcad-import-replay`, the matcher on a revolution's circles: found, ambiguous, missing, no curve or two, a decoder reason other
than no state) and
`a_rolled_back_fillet_without_history_finds_its_edge_by_its_stored_curve`
(`mitcad-import`: a fillet after the marker of a design without history
states comes in as a rolled-back fillet with its edge read; without the
curve it stays a placeholder with `decoder_unresolved`).

## Rolled-back fillets of an edited profile, by their side faces' names (mitcad#3998)

The stored edge curve is the edge as the input saw it when the item was
last computed. A design whose sketch was edited after its timeline marker
was moved back (a line made longer, an offset added) keeps such curves
where the replay's body no longer has an edge: the edge between a
cylinder and the surface of the spline after it moved 5 mm along the axis,
a hole now meets the outer surface elsewhere. Those inputs stayed
`missing_in_replay`. The names still tell the edge: each of its two faces
by a tag its operation chose and that operation's number (`tag 6, ops
[301]`).

- **Decoded** (`core/f3d-design/src/build/side_faces.rs`): a feature
  manager's operation table (class `5D89B935`) numbers the operations of
  its component's items (an extrusion can have two; a deleted item's
  numbers are not used again): `_f3d.ops` of each item. An extrusion's or
  revolution's health object (`B7F34D7B`, the last its main part refers
  to) lists the names its operation gave, each entry with its tag; a side
  face's entry (`335CC7BD`) refers to an object (`2DEE34BE`) that names the
  profile curve the face was swept from by the ids a profile loop's record
  names it with: `_f3d_side_faces` of the item (the tag, the curve's
  sketch-local id, the sketch's index). A face swept from several curves
  has another layout and is left out. An extrusion of a body's face names
  its sides by that face's edges instead (W-301): the list gives each edge a
  tag, by an entry that refers to an edge's recipe, and the side's object
  names the edge by that tag, then the edges at its ends. Such a side has
  `edge` (the names of the two faces along the edge) and `ends` (the same
  of the two edges next to it) in place of the curve. They are used for
  [faces no state holds](f3d-fallbacks.md#items-suppressed-in-the-file), not
  for the edges here.
- **Replayed** (`core/import-replay/src/side_faces.rs`): an input the
  decoder found in no state (`inputs::found_in_no_state`) whose two faces
  are each one tag of one operation is looked for by its names first:
  the item whose operations include the face's (in the component of the
  item that made the edge's body; exactly one), the side face that item
  named with the tag, the MitCad curve of the file's curve in the
  item's sketch, and the replay's side face of the item's feature swept
  from it. The one replay edge between the two faces is the input's edge
  (no side is read from it). Several edges between them are the input's
  edge only as the pieces of one closed edge: the curve the input stores
  is closed, none of them is closed by itself, and they join end to end
  into one loop (the replay splits a hole's rim on a revolved face where
  the faces' seams cross it); separate loops, no edge, or other pieces
  leave the stored curve and then the names read against the replay to
  find it as before (mitcad#3987, [below](#rolled-back-fillets-whose-stored-edge-curves-are-stale-by-their-names-on-the-replay-mitcad4003)).
  Such inputs count as read, and the faces their names were found as are
  kept for the later inputs as mitcad#4003's pairs.

On the design of this ticket (a turned part saved with its marker after
its first sketch, without history, its sketch edited after that) the
revolution's side faces read as the profile's lines and its spline (tags 3
to 7) and the inner offset spline (8); the face of the bore swept from two
lines is left out. The operations 301, 307 and 312 its fillets name are
the revolution's and the two holes' extrusions. The four fillets of the
profile's corners and the fillet of the axial hole's rim (two halves of a
circle in the replay) come in by their names.

Tests: `an_operation_table_gives_each_items_operations`,
`an_operation_table_whose_lists_disagree_is_not_read` and
`a_side_face_key_names_its_profile_curve` (`mitcad-f3d-design`, the byte
layouts), `other_inputs_name_no_side_faces` (`mitcad-import-replay`) and
`a_rolled_back_fillet_without_history_finds_its_edge_by_its_side_faces`
(`mitcad-import`: a rolled-back fillet whose stored curve lies where the
body has no edge comes in with the edge between the side faces its names
give; without the operation numbers it stays a placeholder with
`missing_in_replay`).

## Rolled-back fillets whose stored edge curves are stale, by their names on the replay (mitcad#4003)

The curve an edge input stores ([above](#rolled-back-fillets-of-a-design-without-history-by-their-stored-edge-curves-mitcad3987))
is the edge the item had when it was last computed. A design edited before
its timeline marker after that (a dimension of a sketch before the marker
changed) keeps the old curves for the items
after the marker: they no longer lie on the replay's body, while the two
faces the input names still meet there. Such inputs were `missing_in_replay`
and their items placeholders.

- **Replayed** (`unstated_names.rs`, `Importer::match_dressup_edge` in
  `producers.rs`): where an input the decoder found in no state is not found
  by its stored curve (`missing_in_replay`, or `decoder_unresolved` without
  one), its two names (each face's tag and the operations that made it) are
  read against the replay. Every such input that is found on the replay as
  one edge pairs its two names with that edge's two faces: the inputs found
  so far in the import (kept in `suppressed::Run::unstated`) and the other
  inputs of the design's fillets and chamfers whose stored curves lie on the
  replay's body as it is now (`refs::one_edge_by_stored_curve`, without a
  trace or a deviation note). From the pairs, a name is the face all its
  pairs agree on, or the other face of a pair whose other name is known,
  until nothing changes; pairs that contradict each other settle nothing
  (`unstated_names::solve`). The input's edge is then the one replay edge
  between the faces its names are: a known name's face, or for an unknown
  name any face of its operation's feature that no known name is (the
  feature of the known faces of that operation, or of the item whose
  `_f3d.result_no` the operation is), with at least one name known
  (`unstated_names::edge_between`), on the bodies of the item that made the
  edge's body first. A rolled-back item keeps no result number (-1), so an
  operation that no known name gives names no feature: its face is then one
  whose surface carries the input's stored curve (nine points along it on
  the face's analytic surface within 1e-3 mm, else within the geometric
  tolerance; `refs::faces_carrying_stored_curve`: the edge lay on both its
  faces when it was last computed, and a face whose feature has not changed
  since, such as a hole's, still carries it), that no known name is, and
  whose feature is no other operation's that known names give. A closed
  edge in the file (its recipe names no faces at its ends, its stored curve
  ends where it starts) may be several edges between the same two faces in
  the replay, which splits a hole's circle where it meets a revolved face at
  the faces' seams: the pieces are found together where they are on one
  body and join into one closed loop (`unstated_names::one_loop`). No edge or more than one leaves the input as before,
  with its reason. No side is read from names (as from a stored curve), and
  the input counts as read.
- A found input's pair is kept for the later items: an edge found by its
  names makes its unknown name known.

Tests: `names_are_settled_by_the_faces_their_pairs_share` and
`an_edge_is_found_between_a_known_face_and_the_one_unknown_face_of_its_feature`
(`mitcad-import-replay`, `unstated_names`: the pairs settled, contradicting
pairs, both names known, one unknown, an operation whose feature is not
known, a face that carries the stored curve, two edges between the faces,
the pieces of a closed edge) and
`a_rolled_back_fillet_without_history_finds_its_edge_by_its_side_faces`
(`mitcad-import`: a fillet after the marker of a design without history
states whose stored curve lies nowhere on the block comes in with its edge
between the faces its names are; without the names it stays a placeholder
with `missing_in_replay`).

## Combine tools the design no longer has, by their stored copies (mitcad#4069)

A combine whose tool bodies were made by items the design no longer has
(they were deleted: the tool's recipe points at an object the file no
longer holds) still cut with those tools in the file: its history state
shows the cut, and later items name faces the tools made. The history blob
never held the tools (no state before the combine has a body of their
names), so the decoder's `found` says "the body is not in the history
state", and the combine fell back with "all its tool body references are
lost in the file". The file keeps each tool it cut with in the component's
`.smb` blob, under the names the recipe gives the body (type 3, the same
tag and operations).

- The decoder looks for such a body in the document's `.smb` blobs when the
  history state has none (`inputs::stored_copy`): the one body that carries
  every name of the recipe's body, as `_f3d.stored_copy`
  (`BREP.<guid>.smb#<record>`, the import's `StoredBody::source`). None
  where no body or more than one does.
- The stored geometry gives that body (`StoredGeometry::stored_copy`, read
  from the plain blob in `mitcad-ffi`).
- A combine whose tools are all lost in this way, each with a stored copy,
  comes in as one candidate of two features: a base feature of the copies
  and the combine with them as its tools (`$0.b<k>`), its target and
  operation as decoded, the tools consumed (no later state of the file has
  such a body; the file's "keep tools" has nothing to keep), its inputs read,
  noted "its tools as the file keeps them: the items that made them are no
  longer in the design". The history checks it as any other candidate; the
  item's own feature is the combine, not the base feature
  (`Importer::accepted`).
- Without a copy, or with some tools still found, the combine is
  translated as before.

Test: `a_combine_cuts_with_the_stored_copy_of_a_tool_the_design_lost`
(`mitcad-import`: a block cut by a lost tool whose copy the stored geometry
gives, parametric with a base feature and a cut that consumes it; without
the copy not parametric). The design of mitcad#4069 (`99ef321f` in
`f3d.corpus_designs`) has two such combines.

## Profile faces the design no longer has, by their stored copies (mitcad#4225)

An extrusion may take its profile from a face that no state of the file's
history holds: a backup corpus design (`ebd77010`, and its other version
`a33cb893` in the corpus) extrudes a new body 0.6 mm thick from a face of
an earlier extrusion whose recipe names it `12[357]`, operation 357 being
the extrusion just before it. That extrusion made the faces `13`, `14`,
`22` and `23` of its operation in this history; the selection is older, made
when that extrusion still touched other bodies' faces (the faces the
recipe lists around the face are faces of four bodies, several named with
the negative operation 355 of the extrusion before it), and later edits
made both new bodies of their own. The file says so itself: the input's state object (class
`5FBE538E`, the health of the face input `5662F619`) refers to an object
whose text is `ENTITY_REFERENCE_LOST_USE_CACHE`, where a found input's has
none. The cache is in the component's `.smb` blob: it saves each face the
design refers to as a body of that one face, below the blob's top level,
and the body of record 475 there is a planar face of 1.379 by 2 mm named
`2:12[357]`, a part of the 2 by 2 mm end face the history's extrusion has.
Moved 0.3 mm along the direction the extrusion stores, its middle is the
file's new body's (22.18, 20.48, 65.14) mm, and 1.379 · 2 · 0.6 mm³ is the
file's 1.6549 mm³. So the profile is read from the file, not inferred.

- The decoder looks for a stored copy of a face input that the history
  states do not hold ("the face is not in the history state", after the
  other components' histories): the one body of the `.smb` blobs that is a
  single face carrying every name of the recipe's face, as
  `_f3d.stored_copy` (`inputs::stored_face_copy`, `face_alone_named`), as
  for bodies above. None where no such body or more than one has it; a face
  of a solid with the name is not one.
- `mitcad-ffi` converts the bodies of the `.smb` blobs that are below the
  blob's top level and one face each (`StoredFile::copies`), beside the
  blob's state, never in it; `StoredGeometry::stored_copy` gives them as it
  gives the bodies. (It converts them all: the bodies are read while the
  inputs are found, from the dump as it was before, so which copies the
  inputs name is not known yet; reading only those, the first try found
  none in an import on several threads.)
- An extrusion whose one profile face is such a face, by one distance and
  as a new body, comes in as one candidate of three features
  (`Importer::stored_face_profiles`): a base feature of the stored face, the
  extrusion with that face as its profile (`profile_face` on `$0.b0`,
  `$0:import(0)`) along the direction the file stores (`direction`), its
  distance and taper as decoded, not flipped, read; and the removal of the
  face's sheet (`remove_body`), which the file's design does not have. The
  same flipped follows, inferred. Noted "its profile is the face as the file
  keeps it: the face picked is no longer in the design". The history checks
  it as any other candidate; the item's own feature is the extrusion.
- A join or a cut from such a face (the sheet would be among its bodies), or
  other extents, are translated as before.

Tests: `a_lost_face_is_the_one_stored_face_of_its_names`
(`mitcad-f3d-design`: the stored face of the recipe's name, not a solid's
face of it nor a body's name, none of two) and
`an_extrusion_of_a_lost_face_takes_its_stored_copy` (`mitcad-import`: a new
body from the stored face, its inputs read, the sheet removed; without the
copy no base feature); the ctest `cli.f3d_stored_profile_face` on both
versions of the design (item #39 parametric, verified and read, extruded
from the stored face; skipped without them).

## Faces named by an earlier computation; points inside cut cylinder faces (mitcad#4176)

Two ways a face input was found in the history but not in the replay, both
in a backup corpus design (`ebd77010`, the sketch-dims chain's twelfth
link):

- **Negative operation numbers.** A recipe may list negative operation
  numbers in an entity's names (`2[323, -342, -346]`). Where a profile face
  was selected in an earlier computation of the design (operations 316 to
  351, which belong to no item of the timeline: the history jumps from 127
  to 352), the states before the item carry the face as `2[323]`, without
  them, and the face was "not in the history state". `NamedState::find_face`
  (`mitcad-f3d-names`) now reads such a recipe again with its negative
  operations left out where the first entity's names fit no face as they
  are; the face found then must still be the one face the names fit (or the
  one next to the most of the faces around it, as before). Extrude14 (#32,
  a 2 mm disc extruded from a face) came in parametric.
- **A point inside a cut cylinder face.** The decoder placed a cylindrical
  face's point half way along the axis, on the far side of the widest gap
  between its edges' angles: on a part of a cylinder cut by a slanted
  plane, that middle lay outside the face, 0.43 mm from every face of the
  file's own state, and two delete-face items found no face there (they
  find it now; the face is one wall of a thin closed channel, which the
  other walls cannot close: since mitcad#4226 the delete fills the channel,
  its other walls going with the face, and both items come in parametric,
  [reference/face-features.md](../../model-api/src/reference/face-features.md#delete_face)). A part
  of a cylinder now keeps its middle where it lies in the face, else takes
  the point inside its outline unrolled into arc length round the axis and
  height along it (`cylinder_inside`, the planar faces' `point_inside` in
  those coordinates). A whole cylinder is as before.

Tests: `a_face_named_with_negative_operations_is_found_without_them` and
`a_point_inside_a_cylinder_face_lies_in_its_outline` (`mitcad-f3d-names`:
the cube's top face named with operations its names do not carry, a name
whose other operations fit no face still not found; a part of a cylinder
with a notch in its upper edge whose middle lies outside it, one without
keeping its middle, a whole cylinder).

## Revolves with two side angles (mitcad#3975)

A revolve with two side angles (`TwoSidesAngleExtentDefinition`, the
record's two-sides byte, angle one the `AlongAngle` parameter, angle two
the `AgainstAngle` one) came in as MitCad's `two_sides` extent with the
file's first angle as MitCad's first. MitCad turns its first angle the
positive way by the right hand rule about the axis; the file turns its
first side the other way. The reference model (a rectangle beside a
centre line on the Y axis, 60 degrees to the first side and 30 to the
second) was built as its mirror image (the right volume, the new faces up
to 9.6 mm off) and fell back to the stored body.

Every partial revolve about a sketch line in the reference models agrees:
the two one-angle revolves turn their positive
angle the same way as the two-sided one's first side, the opposite of the
right hand rule about the line from its start to its end. (Those
one-angle revolves came in through the guess with the negated angle;
since mitcad#4648 their sense is read from the profile's side of the axis,
see [*The turning sense of one-angle revolves*](#the-turning-sense-of-one-angle-revolves-mitcad4648).)

- **Replayed** (`features.rs`, `revolve`): a two-sided revolve offers the
  file's way first: the file's second angle as MitCad's `angle1`, its
  first as `angle2`; the angles in the file's order after it, a guess
  (left out when both angles are the same).

Unsure: the reference models' revolves share one layout (the axis line
drawn from the origin up the Y axis, the sketch on XY, the profile on the
+X side); a layout in which the file's first side turns the right hand
way (an axis line drawn the other way, a profile on the other side) gets
the guess. (Since mitcad#4779 the order follows the profile's side of
the axis, as a one-angle revolve's sense does: see [*The turning sense
about axes off the sketch plane and of two-sided
revolves*](#the-turning-sense-about-axes-off-the-sketch-plane-and-of-two-sided-revolves-mitcad4779).)

Tests: `a_two_sided_revolve_turns_its_first_side_toward_the_sketch_normal`
(`mitcad-import`: the file's way comes first, read), and
`cli.f3d_rev_two_sides` (`f3d-rev-two-sides-test.cmake`: the reference
model of `MITCAD_F3D_MODELS` fully parametric with its inputs read and
the quarter tube's volume).

## Fillet and chamfer edges proven by the history step; fillets and chamfers without parameters (mitcad#4375)

The forms as the cadmpeg format description gives them (CC BY 4.0,
attributed to the cadmpeg project).

**Edges proven by the history step** (`core/f3d-names/src/transition.rs`,
`core/f3d-design/src/inputs.rs`, `prove_dressup_edges`). A fillet's or
chamfer's set whose edge inputs did not all decode or were not all found
by their names took its edges from the import's geometric guesses
(inferred). Now the decoder reads them from the item's own history step,
the state before the item against the item's state (entities keep their
numbers from one state to the next):

- a **treatment face** is a face of the item's state on a surface no face
  before it has (the rounding, the bevel);
- a face of the item's state **maps** to the face before it that is the
  same entity on the same surface, else to the one face before it on its
  surface; the **supports** of a treatment face are the faces beside it
  that map to one;
- every edge before the item that two supports of one treatment face
  share and that the item's state no longer has is a replaced edge, unless
  its two faces still meet in a new edge of the item's state (an edge a
  rounding only shortened, such as a wall's edge where the rounding runs
  into it, is made again as a new entity: it was trimmed), and when it
  fits the treatment: along a cylinder's axis, round a torus' axis, in
  a direction of a bevel plane between two planar supports, round a bevel
  cone's axis (the bevel of a circular edge, such as a rounded corner in a
  chamfer's tangent chain) (these two a chamfer only); another surface (a variable, chord-length, asymmetric or
  curvature continuous rounding) when its supports share exactly one such
  edge, or several that all lie between the same two of them (the pieces
  of one chain, mitcad#4691). Directions agree within 1e-6 (unit vectors; the description asks
  for 1e-9, which the file's floating-point directions need not meet).

A fillet or chamfer of one set takes every replaced edge. With several
sets, each treatment goes to the one set of its size: a rounding's radius
(a cylinder's, a torus' minor radius) the set's constant radius, a
bevel's two setbacks (the distances from the replaced edge to the bevel's
edges on its supports) the set's distance twice or its two distances in
either order, within 1e-6 mm; a corner's face of no set's size must only
repeat edges the sets' treatments replaced; no edge may be two sets'.
Anything else, or an edge a set's names found that is not among its
proven edges, and no set takes any; an edge the names found only some
states before the item's own state (whose geometry is that state's) and
that the state before the item no longer has does not count against the
proof (mitcad#4812). The proven edges replace the inputs of
the sets that had one not found (in the order of their entities), each
an edge input whose `_f3d.found` starts with `proven by the item's
history step`; the replay counts them as read, like edges found by their
names (`import-replay/src/features.rs`, `named_edges_read`). A set the
step proves nothing for keeps its inputs and its guesses (inferred). An
item suppressed in the file has no step and is left as before.

**Sizes without parameters** (`core/f3d-design/src/build/fixed_dressups.rs`).
A fillet or chamfer no Design parameter belongs to keeps its sizes as
fixed scalar lanes: parameter holders of the item without a parameter,
each `u8 1 | u32 1 | ref item | u32 ordinal | 00 + f64` (or `01 + u32 0
+ f64`), read in ordinal order. A fillet: one lane a constant radius
(cm); two a tangency weight and a radius; an odd count of three or more a
tangency weight, the start and end radii and `(radius, position)` pairs
(positions strictly increasing between 0 and 1): one variable law; an
even count of four or more one `(weight, radius)` pair a group. Where
each set record links its own holders and group, each set's lanes are its
own. A chamfer: one positive lane an equal distance, two the two
distances; they apply to the one group, or to the one group of edges
among face groups. The sizes come in as numbers without a parameter name
(`radius` with unit `mm` and the value in cm, as other lengths), the
options (continuity, tangent chain) from the set record that holds the
lanes, or the fillet's one set record. Before, such items had no sets and
fell back.

**Full round** (`FullRoundFilletEdgeSet`). A fillet with no lanes and one
group whose set input selects 4, of one face, is a full round of that
face (the face it takes away). The decoder finds the face by its names in
the state before the item and takes as the set's edges those of its edges
the step deleted between it and a rounding's supports, along the rounding
(`transition::full_round_edges`); the replay builds MitCad's Full Round
set (mitcad#2279) on them, whose radius the geometry kernel works out.

**Fillet face groups.** A fillet's group of edges (8) with the set's
holders and a group of faces (16) of the same selection set after it
without holders, the scope's only two groups, are one set: the faces'
edges take the set's size too (`build.rs`, `edge_groups`). A chamfer's
face groups stay groups of their own.

The six fallback proofs for edge recipes that do not decode and the
binding by a lineage key (asset and context UUID) came with mitcad#4386
(the next section); they add evidence per input where the step above
does not prove the edges of a whole set.
The step's group assignment covers constant radii and chamfer distances;
sets of other sizes in an item of several sets are not assigned.

Tests: `transition::tests` (`mitcad-f3d-names`: a rounding, a bevel with
its setbacks, an edge the state keeps, a face made again on its surface, a
full round's side edges), `fixed_fillet_radius_lanes`,
`fixed_fillet_variable_law`, `fixed_chamfer_distance_lanes`,
`full_round_fillet_group`,
`fillet_face_group_after_its_edge_group_takes_its_radius` (`mitcad-f3d-design`),
and `step_proven_dressup_edges_match_the_reference_dumps`
(`core/f3d/tests/read/design_models.rs`: on the reference models of
`MITCAD_F3D_MODELS`, each fillet's and chamfer's dump edges are among the
edges the step proves for its set).

## Fillet and chamfer edges by their recipe's topology and their lineage key (mitcad#4386)

The forms as the cadmpeg format description gives them (CC BY 4.0,
attributed to the cadmpeg project).

**Members that do not decode** (`core/f3d-design/src/build.rs`,
`member_input`). A fillet's or chamfer's group with one member whose
recipe did not decode (its names do not read, or it has no recipe: a
compact persistent identity) lost all its members, and the item's other
sets lost theirs where they were read together. Now such a member stays in
its group as an edge input marked `_f3d.undecoded`, with what the decoder
reads of it: the words after its recipe's type `edge_recipe_data`
(`_f3d.program`) and its **lineage key**, the asset and context GUID of
its reference (`_f3d.lineage`, every member carries one; a context GUID in
braces reads as the same GUID). The decoder keeps the members of a set with
such a member under `_f3d_members` and gives the set no edges
(`park_undecoded`), so that a dump read without the inputs' pass is as it
was; the inputs' pass takes them back (`inputs::unpark_members`), proves
what it can, and gives a set with a member still not proven no edges again
(`drop_undecoded`): the import guesses them, as before.

**The program** (`core/f3d-names/src/recipe_program.rs`). An edge recipe's
words after its type: a prelude (`-1 -1 2 0 t 1 t`, or `0 t n 1 t … n t`),
the clause count and a tag, and each side clause (its header count and
value, its scalars, each followed by a tag; a field-program prefix, the
compact `0` or fields `x1 … xk f 0 0 -1`; a count of topology entries of
eight words: selector, the edge count of the loop it names, and two
triplets `[v, e, v]`), each side followed by one tag. Tags are -1, 0 or 1.
The program is the **standard structured tail** when exactly one division
of its words into these parts exists. An input whose program is not
standard keeps it (`_f3d.program`); it is read as a surface patch edge's
alternate tail (root 2, two clauses of six `-1`-delimited fields, entries,
`-1`, an optional final 0), else as its counted blocks of well-formed
entries in order (nonnegative, strictly increasing selectors, positive
counts, triplets whose vertex lies in the loop). A triplet names the edge
before its vertex (`e = v - 1`: ordinal `(v + count - 2) mod count`) or
after it (`e = v`: `v - 1`).

**The six fallback proofs** (`core/f3d-names/src/recipe_proofs.rs`). On the
item's history step, the edges before the item that it **deleted** and
those it **changed** (deleted, or kept with another record: a new
revision), and each face's loops in coedge order:

- each prefix reference (an entity of the recipe's names) names faces
  before the item, and faces new in the item's state mapped to the one face
  before on their surface; its **changed reference-edge set** is the
  changed edges of their loops;
- a selector's **boundary-count set** is the changed edges with a loop of
  each of its entries' counts, its **incidence set** (where every triplet of
  it names an edge) those with each count and ordinal its triplets name; a
  triplet's **historical set** is the changed edges at its ordinal in a
  loop of its count.

The proofs intersect, with the nonempty changed reference-edge sets: the
sets themselves (at least two: reference), every selector's incidence set
(incidence), every boundary-count set (cardinality), the historical sets
of every entry whose two triplets name one edge (common triplet), per
selector of the first two sides the first triplets' and the second
triplets' historical sets as two pairs (cross-clause triplet); and every
historical set with the deleted edges (deleted triplet, which must lie in
the reference sets where they share edges). A proof resolves when one edge
is left; every resolving proof must name the same edge, in one history
only (`inputs::prove_recipe_edges`).

**The lineage key** (`inputs::lineage_binding`). Where several histories
hold the item's state, each other fillet or chamfer whose members carry the
same key and whose state one history alone holds contributes that history
when it is one of the item's; all must name the same, and one must. The
step proof of mitcad#4375 and the fallback proofs then look only there. A
member without a recipe, the only member of the item's only set, takes the
one edge its bound step treats (the whole deleted set does not assign it).

**Order.** After the names (and the inputs they found) and the step's set
proof of mitcad#4375, an input still not found takes the edge of its
fallback proofs or its lineage key; the note (`_f3d.found`) is `proven by
the item's history step and the topology of its edge recipe (…)` with the
proofs that named the edge, or `… and the lineage key of its reference`,
followed by the history and state; the replay counts it as read. The guess stays only where no proof applies,
still inferred. An item suppressed in the file has no step and keeps its
inputs.

Not done: the description's whole-body recipe operands of a lineage key
(their persistent face references as a selector of the history): the
decoder reads no whole-body operand of a fillet or chamfer, and a design's
other bodies' operands are not matched by key.

**Measured (mitcad#4596).** An import of the fallback chain's 43 fillet and
chamfer ranks on dev after mitcad#4386 (the coverage run of 8.12.2026
had each fall back first on a fillet or chamfer): 26 import fully
parametric (19 with the replay matching the file, 7 with small
differences left), 7 more import that fillet or chamfer parametric and
fall back later on another item, and 10 still fall back on it, none of
them on an edge that is not proven (the kernel's result, its time, a
state before it that already differs, or a result the file's history
does not hold). In those files every fillet's and
chamfer's edges are found by their names (or their stored curves), and
the history step's set proof gives the edges of two items; no input there
has a program outside the standard tail or a member that does not decode,
so the six fallback proofs and the lineage-key binding found nothing. The
edges the import still guesses in them (marked inferred) are of two
kinds, neither of the rules left out above: names whose faces an earlier
edit took out of the model (the file's own item skips them), and steps in
which no new face is a rounding or bevel the step proof reads (its
census in the trace says why: fewer than two supports, supports sharing
no deleted edge, or a surface that fits none of the deleted edges).

**Trace.** With `MITCAD_IMPORT_TRACE` the inputs' pass prints, per fillet
or chamfer, how the history step proved its sets' edges or why not (no
step, no treatment with the census of the step's new faces
(`transition::treatments_counted`), a treatment of several sets' sizes,
treatments of no set's size, an edge of two sets), each edge the
fallback proofs or the lineage key proved, and the count of edge inputs
not found whose recipe is the standard tail, which no fallback proof
reads.

Tests: `recipe_program::tests` (`mitcad-f3d-names`: triplets,
counted preludes and extended prefixes, programs outside the grammar,
a surface patch tail, scanned entries), `recipe_proofs::tests` (the six
proofs on a made-up step: entries with references, triplets
of two sides without references, disagreeing proofs, an underived
triplet), `fillet_member_that_does_not_decode_keeps_its_group` and
`inputs::tests::a_set_with_a_member_that_does_not_decode_is_taken_back_then_left_without_edges`
(`mitcad-f3d-design`).

## Replace faces, stored scale factors and offset faces by the history (mitcad#4376)

From cadmpeg's format description (CC BY 4.0, the cadmpeg project; its
code is not used).

**Replace face** (`ReplaceFaceFeature`, class `8BD31492`, version 1) was a
class the decoder did not know: the item came in as the file's stored
bodies. Its record (`classes::REPLACE_FACE`) holds, after the header,
`u8 0` (no root references), a flag (`0`, or `1` and a `u32` word), the
tangent-chain byte (1: the faces tangent to those replaced are replaced
too), `u32 n | n refs` to the input slots of the replacement, `u32 m | m
refs` to the slots of the faces it replaces, and a null GUID; the item's
inputs list each slot with its members. A replacement slot has role 9
(faces of a body, or a whole body) or 33 (an entity: a construction
plane); a replaced-face slot role 16.

- **Decoded** (`build.rs`, `Builder::replace_face`): `isTangentChain`,
  `targetFaces` (the replacement's members: faces by their names, a body,
  a construction plane) and `sourceFaces` (the faces replaced). A slot of
  another role, or a member that does not decode, leaves that list out.
  Their faces are looked for in the history as other items' faces are
  (`inputs.rs`, `resolve_replace_faces`; the replacement also in other
  components).
- **Replayed** (`ops.rs`, `replace_face`): a `replace_face` of the faces
  the file names onto the replacement, with the file's tangent chain, its
  inputs read, tried first. Where the replay has no face for one of them,
  or that replacement fails, the faces the history's next state lost are
  taken, as for a dump that names none (inferred).
- **The tangent chain over rounds** (replayed since mitcad#4429, the next
  section; what was missing then:). On the reference
  model with the chain on (a block's top face, its two long top edges
  rounded, replaced by a plane above it), the file moves the top face
  onto the plane and carries the rounds up with it: the long sides
  extend, the rounds stay (8 faces before and after, the volume grows by
  exactly the top's area times the distance). MitCad's chain
  (`tangent_closure` in `geometry/src/faceops.cpp`, `replace_faces`) takes
  the top face, the rounds and the long sides tangent to the rounds, which
  are not all planar; the slab between them and the plane removes and adds
  nothing ("the target does not meet the body where the faces are"), and
  the history's faces (the top face and the rounds the state no longer
  has) are not all planar either. What it needs: a replace face whose
  chain carries the faces tangent to the faces replaced along with them
  (the rounds moved with the top face, the faces beside them extended)
  instead of replacing them by the target.
- **The surface extrusion beside it** (read since mitcad#4429; an extrusion of one sketch line
  into a surface, `isSolid` false) comes in parametric with its inputs
  unknown: the curves its profile names (`wall_curves` exact) are no
  decoded region set, and no reading of the extrusion marks those inputs
  read (`features.rs`, `extrude`).

**Scales without parameters.** A scale whose factors are no parameters
(neither `ScaleFactor` nor `ScaleX`, `ScaleY`, `ScaleZ`) now has its stored
factors as fixed values (`scale_stored_factors`): the matrix form (after
the root part `u32 word | u32 n | n` body groups, the centre, four
optional factor slots of `u8 0` or a reference, `u8 0`, a row-major 4x4
matrix and a null GUID) by its diagonal, where the matrix's other basis
entries are zero and its last row `(0, 0, 0, 1)`; else the positive
uniform factor right after the root part (the legacy and counted-group
forms; in the modern uniform form the root part's attribute flag and
empty count are the factor kind word). Equal factors are a uniform scale.
Scales with parameters (every one of the reference models and of the
coverage run's ranks) are read as before (mitcad#3935).

**Offset faces by the history.** An offset of faces whose face inputs the
replay has no face for (their names find none) is now proven by the history
(`offset_history.rs`): between the replay's bodies and the next states'
changed bodies, the faces the state no longer has (each point off every
face after it) are the faces the item changed. Where each of them lies on
a plane, cylinder or cone, those that moved by the distance's length
along their normal (a plane of the same normal that far away, a cylinder
on the same axis with its radius that much larger or smaller; a cone
follows no offset) are the selection when they number exactly the item's
distinct face inputs, offset by the item's distance parameter, a guess
the history checks (inferred). Any other count leaves the selection
unproven and the item falls back as before. The 253- and 264-byte frames
of the description are read by the item's inputs and its parameter's
role, which do not depend on the frame's length.

Tests: `replace_faces_by_their_runs_and_slot_roles` and
`scales_by_their_stored_factors` (`mitcad-f3d-design`, synthetic streams),
`replace_faces_the_file_names_come_in_read` (`mitcad-import`: the named
face read; a face the replay lacks, the history's), the unit tests of
`offset_history.rs` (`mitcad-import-replay`: planes and cylinders that
follow an offset, the selection by the count of inputs), and
`cli.f3d_replace_face_<variant>` (`f3d-replace-face-test.cmake`: the
three reference replace faces of `MITCAD_F3D_MODELS` with the tangent chain
off, each fully parametric, the replace face verified with its inputs read
in the report).

## Coincident faces facing opposite ways; the offset of spherical pockets (mitcad#4443)

**Faces resolved by the way they face.** A face input is looked for
through its decoded point (`refs::resolve_face_where`). Two faces of
different bodies can lie at one place with one area, facing opposite
ways: a split of a ball retainer by its eight balls leaves each pocket of
the retainer and the piece the ball cut out of it a face each on the
ball's sphere. The offset of the eight pockets found four of them on the
retainer and four on cut-out pieces (whichever body came first), an offset
of five bodies where the file changes one. The face side the lookup now
takes between faces that fit equally well (mitcad#4383: the one facing
the way the decoded `normal_at_point`, oriented by the face's sense in
the file, says) settles it: the pockets' decoded normals are the
retainer's, and in the import lab (with the same side rule, taken before
equal fits only) all eight pockets resolve on the retainer piece (88
faces), one `offset_face`. The pockets' decoded faces carry no area, and
the two faces at each pocket lie on one sphere, so their fits are equal.

**The offset of the pockets.** With the selection the file's, the offset
of the eight spherical faces (radius 1.96 mm, by -0.1 mm: the pockets grow
to 2.06 mm and the retainer piece goes from 54.714 to 33.733 mm³, as the
file's state after the item has it) still fails in the kernel, also on the
file's exact stored body of the state before the item (`--retry-bodies
replace`), so the cause is the kernel's offset, not the replay's bodies:

- the offset of the body (`move_faces` in `geometry/src/faceops.cpp`,
  `BRepOffset_MakeOffset` with the eight faces offset and the others
  kept) is not done after 11 s with `BRepOffset_CannotExtentEdge`: in
  `BRepOffset_Inter2d::ConnexIntByInt` an image of an edge of one of the
  faces could not be extended (`ExtentEdge`). Each pocket meets, at convex
  edges that are B-spline intersection curves, two tori of the retainer
  (major radius 10.509 mm and 4.691 mm, minor radius 2 mm, their tubes'
  centres 2.967 mm from the ball's centre), the bore's cylinder (radius
  6.663 mm) on each side and a surface of revolution on each side;
- the regions the faces enclose (`move_through_region`) build an invalid
  shape after 37 s.

Which edge's extension fails needs the state body in DRAW (the follow-up
of mitcad#4443). The import's trace (`MITCAD_IMPORT_TRACE`) now writes the
offset's `offset faces trace:` lines: the distance, each moved face's
surface, each of its edges with the face beyond it, how the two meet by
the kernel's own analysis (convex, concave, tangent), the kernel's
`BRepOffset_Error` where its offset is not done, and how long the offset
of the body and the regions the faces enclose took.

Tests: `a_face_on_another_one_is_the_one_facing_the_files_way`
(`mitcad-import`, mitcad#4383's synthetic case) and `cli.f3d_offset_pockets`
(the design by its content id under
`MITCAD_F3D_MODELS` or `MITCAD_F3D_BACKUP`; the offset's definition one
offset of the eight pockets on one body, the item parametric, verified and
read, or falling back with the kernel's offset of those faces only; no
other fallback but base features).

**The kernel's cause (mitcad#4470).** With the offset's exact input in DRAW
(`MITCAD_OFFSET_DUMP`, [development.md](../../../docs/development.md)) the
failing face is not a pocket but the bore beside one: each pocket pierces
the bore, and the image of the bore's edge to a pocket was the whole ring
of the bore's section with the pocket's sphere, closed on itself
(`ConnexIntByInt` returned at `GetEdgesOrientedInFace`'s empty chain,
mitcad#3384, not in `ExtentEdge`); behind it the rim's edges to the web and
to a torus lie on one circle and their images met in no point. Port patch
4470 fixes both (`third_party/vcpkg-ports/docs/opencascade-patch-tests.md`,
section 4470): the eight pockets' offset is a valid solid of 33.752 mm³
(the file's 33.733), and `cli.f3d_offset_pockets` requires the item
parametric, verified and read. The final bodies still differ from the
file's: the two halves of that piece (split after the offset) by +0.06 %
in volume, above the 0.01 % of the final bodies' warning; where the
0.019 mm³ lie is not yet found.

## Replace faces carrying their tangent chain; surface extrusions along named curves (mitcad#4429)

**The tangent chain over rounds.** The reference model with the chain on
(a block 6 x 4 x 2 cm, its two long top edges rounded with radius 0.3 cm,
the top replaced by a flat surface 0.5 cm above it) stores after the item:
the top at the surface, the rounds with the same radius and their axes
0.5 cm higher, the long sides 2.2 cm high (extended to the raised rounds),
8 faces before and after, the volume 12 cm³ larger (the block's whole
section, 6 x 4, times 0.5). That is the tangent chain (the top, the rounds
and the sides tangent to them) moved rigidly by the top's translation
onto the target: the sides, parallel to the motion, are moved along
themselves and so only extended. MitCad's own chain replaces every face
of the chain by the target, which here is no region at all.

- **Replayed** as `replace_face` with `carry_tangent` where the stream
  decoder reads the tangent chain on (`ops.rs`, `replace_face`): the
  kernel's `replace_faces_carrying_tangent`
  (`geometry/src/replace_carried.cpp`) moves the whole chain by the
  translation that puts the faces replaced (flat, parallel to a planar
  target) on the target, with Move Face's rebuild
  (`move_faces_rigidly`: the faces around extend or shorten to them), and
  names the faces replaced `<feature>:replace(<face>)` as `replace_faces`
  does. The faces, the replacement and the chain are the file's: read.
  Where the chain adds no face the result is the plain replace face's, so
  the three references with the chain off are unchanged.
- A dump without the decoded chain keeps `tangent_chain` without
  `carry_tangent`, as before.

**Surface extrusions along named curves.** An extrusion into a surface
(`isSolid` false) whose profile names its sketch curves (`wall_curves`
exact: the open path the profile references list) now counts its profile
as read, as a decoded region set's regions are: with its other inputs read
(operation, start, extent), its inputs are `read` (`features.rs`, `extrude`,
`surface_curves_named`). Curves taken from a sketch without regions because
the profile names none stay inferred.

Tests: `geometry.replace_face_carried_chain` (a synthetic rounded block
raised, lowered and replaced onto another body's face, the volume by the
section times the distance, the rounds' axes and the sides' heights; no
tangent faces as the plain replace face; a tilted target refused),
`replace_faces_with_the_files_tangent_chain_carry_it` and
`a_surface_extrusion_along_the_curves_its_profile_names_is_read`
(`mitcad-import`), `carry_tangent_is_off_unless_given` (`mitcad-model`), and
`cli.f3d_replace_face_<variant>` now with `rounds` (the reference above)
and every modeling input read in all four references (before: the rounds
model 5 of 6 items parametric, the replace face a fallback; each reference
one input unknown, its surface extrusion).

**Scales and offset faces on dev (import lab, December 2026).** The three
Scale ranks of the coverage run (a uniform, a non-uniform and one in an
eight-item design) are fully parametric with every input
read. The OffsetFaces design (one design in three folders, 70 items) still
has its Offset Faces item fall back with "the neighbouring faces cannot
follow the moved faces", the same in all three: the replay before it matches
the file's state for the item's component within 1.1e-5 mm; the file's next
state changes one body of it (88 faces before and after, the volume
33.733 → 54.714 mm³), while the item's eight spherical pocket faces, as
read, lie on five bodies of the replay, whose offset by the item's distance
the kernel's offset of the body does not complete. Which of the five fails,
and whether the faces should lie on one body, is the follow-up's.

## Offset of faces carrying its chain: facets where roundings end (mitcad#4600)

On a reported plate (two pockets with a rib between them, the rib's walls
bevelled at 45 degrees at the pocket corners), the offset of faces that
carries its tangent chain (mitcad#4531) read the 74 roundings beside the
chain and took the two last rim roundings away, then the geometry kernel
refused the rim rounding of the second pocket ("unable to remove the
feature", all 9 faces kept).

- **Where the replay deviates first.** The rim rounding (item Fillet21)
  rounds the rim from one of the rib's bevels round the pocket to the
  other, and not the rib wall's rim. The file ends it on the rib wall: the
  rib wall's rim edge it leaves runs 39.374 mm (y 43.313 to 82.687). The
  replay's rounding ends at the corner between bevel and rib wall, closed
  by a small plane in its section (0.0537 mm², r² - πr²/4 at r 0.5), one
  at each bevel, with no name. The rib wall's rim edge it leaves runs
  38.000 mm, and the replay has 2 faces more than the file's state. The
  rib wall's later rim rounding (Fillet22) leaves those planes as
  0.0222 mm² facets between the two roundings and the top. Both items
  still verify (the volumes agree).
- **Why the removal failed.** The roundings are taken away feature by
  feature, the last first. The rib wall's rounding came away and grew the
  facets back to 0.0537 mm². The rim rounding's removal then had to keep
  every face beside it, the facets too, but they have no room once the
  rounding is gone. In DRAW on the replay's body: the rounding alone is
  refused, with its two facets it comes away in 0.3 s (valid, 352 faces).
  The two roundings with their facets come away in 0.46 s at once; without
  the facets they are refused.
- **Now.** A facet where roundings end is taken away with them. Such a
  facet meets them only along sharp edges, is bounded otherwise by the
  faces they join and the face they run into, and lies within their radius
  of them (`corner_facets`, `geometry/src/draft_rounds.cpp`). The features
  whose roundings end on one facet are taken away together. On the plate
  the two rim roundings and their facets come away in 0.5 s, then the next
  rim rounding in 0.4 s.
- **Still open (the follow-up's).** The next group is the network of
  roundings at the rib's feet: three features (9, 14 and 3 faces), taken
  away together because they meet smoothly. Their removal ran past the
  item's minute; in DRAW at once it does not end within 15 minutes. One by
  one, the last first, the last (a rounding of 1 with a ball corner between
  the earlier ones) is refused at once and the one before after 49 s. The
  two last together come away in 4.8 s (valid). Then the first (9 faces,
  roundings of 2 along both pockets' lower step) does not end within 14
  minutes. So the item still falls back. Before, the import never got this
  far.

Tests: `test_rim_rounding_ending_at_a_bevel_comes_away_with_its_facets`
(`geometry.offset_face_carried_chain`): a synthetic pocket with the same
bevels, its rim rounded but along the rib wall. The kernel refuses the
rounding without its facets and gives the sharp plate back with them
(checked in DRAW). The offset grows the pocket by 0.1 and makes the
rounding again with its facets.

## The turning sense of one-angle revolves (mitcad#4648)

A revolve of one angle that is not a full turn offered MitCad's positive
angle first and its negation as a guess, and its inputs were not read: the
import did not know which way the file turns. `f9d49409`'s lid Revolve1
(#125, the eighteenth link of the sketch-dims chain) was parametric with the
positive angle, the one the history confirmed, but inferred.

**There is no sense byte.** The revolution record's bytes after the root
part are the operation, the constant 2, an unknown byte, the project-axis,
solid, symmetric and two-sides flags and the angle holders
(`f3d-decode`, `revolve_fields`); none changes with the turning sense. The
API reference dumps give a flipped one-angle revolve as a negative angle
(`-36 deg`): the angle's sign is the flip, and the parameter's value
carries it into the import already.

**The rule.** The file turns a positive angle so that the profile moves
toward the sketch's normal. Checked on every partial one-angle revolve with
a known result:

| Case | Axis | Profile seen from the normal | Angle | The turn moves the profile toward the normal | The turn is right-handed about the axis line |
|---|---|---|---|---|---|
| The two one-angle reference models (mitcad#3975) | sketch line up the Y axis | right of the line | positive | yes | no |
| A design's join (three copies in the two corpora; their dumps and the census' settled history agree) | origin Z axis, sketch on a vertical plane | right | `-36 deg` | no (a negative angle: away) | yes |
| A backup design's join | sketch line along −X | right | `90 deg` | yes | no |
| `f9d49409` #125 | sketch line drawn from +x to −x | left | positive | yes | yes |

(The sense in the dumps' rows from the item's change of the bodies' first
moments against the profile's centroid; `f9d49409`'s from the candidate the
history state confirmed, 3.8e-6 off.) The rule "the right hand rule about
the axis line" fails three of the four rows, and the rule "always its
opposite", which fits the first three, fails `f9d49409`, whose line is drawn
the other way.

**Read** (`import-replay/src/features.rs`, `revolve`,
`RegionSet::negated_turn`). MitCad turns a positive angle by the right hand
rule about the axis line's direction (a sketch line from its start to its
end, an origin axis along +X, +Y or +Z), which moves a region on the left of
the line, seen from the sketch's normal, toward the normal. So for a
one-angle partial revolve whose symmetric flag is decoded as off, about an
axis that lies in the sketch plane, the selected regions' centroids decide:
all on the left, the file's angle as it is; all on the right, its negation.
That extent is tried first and counts as read; the other stays after it as
a guess, so a history state turned the other way still picks it (inferred).
Regions on both sides of the line or a centroid on it, or an undecoded
symmetric flag leave both as before: the positive angle first, neither
read. (An axis off the sketch plane and two-sided revolves: since
mitcad#4779 the same rule, see [*The turning sense about axes off the
sketch plane and of two-sided
revolves*](#the-turning-sense-about-axes-off-the-sketch-plane-and-of-two-sided-revolves-mitcad4779).)

Tests: `a_one_angle_revolve_turns_the_profile_toward_the_sketch_normal`
(`mitcad-import`: a rectangle beside a centre line drawn up and drawn down
takes the negated and the plain angle, read; a history state turned the
other way takes the guess, not read) and `f3d.corpus_designs` (`f9d49409`'s
row lists #125 as read).

## Offset of faces carrying its chain: corner patches at a pad's top (mitcad#4687)

On the reported plate of mitcad#4600 the offset of faces carrying its
chain took the last rim roundings away and then ran past the item's minute
on the network of roundings at the rib's feet: three features (9, 14 and 3
faces) taken away together because they meet smoothly. Under each pocket
the plate has a pad (z 0 to 4, its sides part of the chain) whose top
edges are rounded with 2 (the first feature) and whose vertical corners
are rounded with 2 by a later feature; the other two round the pocket
walls' feet and the corners at the rib.

- **Where the time went.** Traced inside the geometry kernel's removal
  (DRAW on the replay's body before that removal, the faces named by the
  dump): the gap filling, in the trims of the faces grown round the gap.
  At each top corner of a pad the later corner rounding ran into the top's
  roundings on a patch of 2 mm, a B-spline octant of radius 2 whose
  parameters run together along its side on the corner rounding. It is
  neither in the chain nor a rounding beside it (the smooth test cannot
  measure that side), so the removal kept it and grew it as one of the
  faces beside the gap, by the kernel's own reach, the diagonal of each
  connected set of faces taken away (50 mm and more; one grown patch
  spans 27 by 18 mm). Each of the seven patches took from 2 to 160 s to
  trim, once for each set of faces beside it; then the rebuilding and the
  retry with the faces beyond the adjacent ones (port patch 2715) repeated
  it. Capping the growth alone did not help: all 26 faces with the faces
  grown by 4 mm ran 325 s and were refused, by 6 mm the gap filling ran
  557 s.
- **Why the last feature alone is refused.** Its removal fills its gap,
  but rebuilding the solid from the faces drops a conical face 40 mm away
  under the plate (z -2.7 to -0.3), so the removal is refused as one that
  lost a face that stays. The features one at a time are not needed
  now: the three together come away at once.
- **Now.** A corner patch where the roundings taken away run into a
  rounding that stays goes with them: a face that is no plane, meets two
  of them smoothly and fits within twice their largest radius
  (`corner_patches`, `geometry/src/draft_rounds.cpp`). The faces beside
  them are grown by three times the group's largest radius
  (`kExtensionRadii`; by the kernel's own reach only where that does not
  close the gap). In DRAW the 26 faces and the 7 patches come away in
  1.2 s (valid, 344 to 311 faces); with the faces grown by 5 to 8 mm the
  same, by 3 or 10 mm refused. With the offset's trace a removal's steps
  that run longer than half a second are named, with when they began. In
  the import the last rim roundings come away in 1.3, 1.0 and 1.0 s (the
  faces grown by 1.5 mm), the foot group with its 7 patches in 2.4 s.
- **Still open (the follow-up's).** The next group: the roundings of 5
  along the far walls' rim chamfers (2 faces) with the side walls' corner
  roundings of 2 running on round them and the chamfers (8 faces). Their
  removal is refused whatever the growth (4 to 15 mm, and the kernel's
  own): the faces filling the gap close no solid, and the retry with the
  faces beyond finds none. With the faces grown by 15 mm (3 radii of 5)
  that took the rest of the item's minute, so the item still falls back.

Tests: `test_pad_top_roundings_come_away_with_their_corner_patches`
(`geometry.offset_face_carried_chain`): a synthetic pad 40 x 40 x 4 on a
plate, its top edges rounded with 2, then its vertical corners with 2. In
DRAW its four top roundings with their four patches come away in 73 ms,
giving the pad with its corners rounded up to the sharp top (its exact
volume); without the patches, grown by 6 mm, the kernel ran 130 s and gave
25 faces and a wrong volume. The offset grows the pad by 0.1 and makes the
top's roundings again.

## Fillet-chamfer ranks after mitcad#4596: profiles that taper to a cusp, free-form rounding chains (mitcad#4691)

The ten fillet-chamfer ranks of the fallback chain whose next cause
mitcad#4596 named, each traced to the first point where the replay
deviates from the file (content ids; the ranks of
`f3d-fallback-chain-classes.tsv`):

| rank | design | first deviation | on the file's state | where it goes on |
|---|---|---|---|---|
| 91 | `12ba73d9` | none: 110 of 115 items parametric, all verified, the replay matches the file | | done (`f3d-designs/12ba73d9.txt`) |
| 124, 146 | `98a29231`, `24523ade` | Fillet17 (item 22): one torus face of 7.531 mm² where the file has two (5.446 and 2.085 mm²), free-form faces 0.003 mm² apart; OffsetFaces1 (item 69) then cuts its cells of 67.9 and 67.5 mm³ almost wholly outside the body (0.08 mm³ taken, the file 226.0 mm³) | not retried (the bodies count as the state's) | mitcad#4763 |
| 125 | `0974db2f` | Fillet9 (item 23): a rounding face per edge piece, two of the file's 1.623 mm² faces as two of 0.811 mm² each (85 faces against 83); Fillet10's tangent chain then crosses the extra edge, is wider than a face, or runs out of time | not retried (nothing to replace) | mitcad#4762 |
| 132 | `dcef7824` | Fillet2's rounding ends: two small end planes of 0.108 mm² where the file has four of 0.049 mm², its cylinders 0.006 mm² shorter; 23 of 23 items parametric and verified, the final body 0.0006 mm off | | done (within the tolerance) |
| 147 | `3fe35ae9` | none before Chamfer1 (item 19, the state's 43 faces): a wall's foot broken into two pieces by ribs lower than the chamfer; each piece's bevel runs on along the whole wall over the ribs and the other piece, so both at once made two blends one over the other (an open, invalid solid of 49 faces) | the same on the file's own stored state (its 43 faces): each piece alone gives the file's result (44 faces, 601.5 mm³ added), both at once the invalid solid | mitcad#4672 (port patch 4672; mitcad#4760 found it the same) |
| 151, 158, 161 | `fc4f1709`, `de7b8b9d`, `a9e82a9a` | Extrude8 (item 50): a profile region's wire self-intersects at a cusp (below) | the profile alone fails | fixed here |
| 157 | `53790e1a` | Fillet20 (item 64), a 1 mm fillet of ten edges where a gusset's chamfered side meets a wall: all at once the kernel's two roundings cross on the narrowing side face (below); one tangent chain at a time it removes 2.33 of the file's 6.64 mm³, a corner face 0.405 mm off (refused since mitcad#4830). C-Pattern10 (item 65) copies exactly that: 7 × 2.33 = 16.36 of the file's 46.44 mm³ (mitcad#4844) | the same on the file's exact state: all edges at once fail there in 0.2 s, not for want of time (mitcad#4990) | port patch 5016 (mitcad#5016): reported as overlapping, the convex chains first and the concave ones on that result, within 0.0002 mm of the file's faces on its state (below) |

**Profiles that taper to a cusp** (`geometry/src/profile.cpp`,
`widen_crossing_cusps`). Extrude8 of the three designs extrudes a disc of
radius 100 whose sketch divides it into seven regions: a lobed outline of
arcs of radius 94 and 97, and five pieces between it and the circle,
bounded by arcs of radius 15 that touch the circle from inside. The
region between two lobes tapers to a point at each touch: its wire runs
along the arc of 15 to the circle and back along the circle. The sketch's
values put the arcs 2.5e-10 to 7e-11 mm outside the circle, so the two
cross 5e-5 to 9e-5 mm from the vertex and stay within OCCT's intersection
tolerance (1e-10) for about 1e-4 mm; the wire check took the wire for
self-intersecting, and the extrusion fell back. Where the check reports
two edges of a loop crossing and they leave their shared vertex in the
same direction, the vertex's tolerance is now widened (only then: a cusp
the check takes as it is keeps its vertex) to the distance up to which they stay within 1e-9 mm of each
other (at most 1e-3 mm, a tenth of the import's geometric tolerance), as a
hole that touches the outer boundary shares its vertex (mitcad#235).

**Free-form rounding chains** (`core/f3d-names/src/transition.rs`). The
history step proof read a rounding face of another surface (a free-form
rounding between two earlier roundings) only where its supports share
exactly one deleted edge. Fillet17 (item 33) of the three designs makes 16
such faces between earlier roundings, each with supports that share more
than one deleted edge, and the step proved nothing (the census: 16 faces
whose surface fits none of their shared edges, "other"), so its 16 edge
inputs, not found by their names, came from the geometric guess
(inferred). A face of another surface now takes all the shared deleted
edges when they lie between the same two supports (the pieces of one
chain, each face of the chain beside every piece); a fillet of one set
takes every replaced edge, as before. Whether Fillet17's faces are of
that kind is to be seen on an import of the designs.

What is left in the three designs after Extrude8: Fillet34 (item 137) and
Fillet44 (item 191) of `de7b8b9d` and `a9e82a9a`, whose rounding is wider
than a face it would take away on the replay and 2.4 % off on the file's
state 456, and C-Pattern12 (item 137) of `fc4f1709` (no copy of Extrude38
reaches a body).

Tests: `test_a_loop_that_tapers_to_a_cusp` (`geometry/tests/test_profile.cpp`:
an arc of 15 reaching 2.5e-10 mm past the circle of 100 it touches inside,
the face valid with its vertex's tolerance between 1e-4 and 1e-3 mm, its
area and its prism's volume), and
`a_free_form_rounding_takes_the_pieces_of_one_chain_between_its_supports`
(`transition::tests`: two pieces of one edge replaced by a face of another
surface; none for a chamfer; none where the shared edges lie between other
faces too).

## A pattern of a fillet built one tangent chain at a time (mitcad#4761)

Rank 157 of the fallback chain (content id `53790e1a`, 66 items): every
item before C-Pattern10 (item 65, a circular pattern of Fillet20, compute
optimized) is parametric and verified. Fillet20 comes in as four features,
one tangent chain at a time (F86 to F89). The pattern's objects were
tried twice: as decoded without the fillets among them, which for a
selection of the fillet alone kept only the first of its features (F86:
+42.76 mm³ against the file's -46.44 mm³), and with them (all four:
-16.36 mm³, 37 of the new faces up to 0.40 mm off at every copy).

**One item, all its features** (`Importer::objects` in
`core/import-replay/src/ops.rs`, `all_its_features`). A selection of
fillets and chamfers alone now takes every feature the import made for
each item, as the file's one item does; a fillet that did not come in as
features keeps its one feature as before. Test:
`chained_fillet_pattern_tests::a_pattern_of_a_chained_fillet_alone_copies_all_its_features`.

**The copies' 0.4 mm** (open). With the file's compute option the
pattern copies the material the four features added and removed
(`face_copy.rs`: `Kernel::feature_changes` of the body before F86 and
after F89, the removed solids cut at every element, the added ones
joined where their seam stands on the body, `Kernel::supported_copies`).
The file removes 46.44 mm³ in all, the copy 16.36 mm³: about 30 mm³ of
removed material, or of added material cut off, differs. The import's
trace now says, per body, the volumes of the added and removed solids
and whether each added one has a seam, how many removed copies reach the
body, how many added copies stand and their volumes, and the body's
volume before and after the cut and the join (`face-copy:` lines,
with `MITCAD_IMPORT_TRACE` or `MITCAD_BOOLEAN_TRACE`). Which of these
steps loses the material at every copy is to be read from one import of
the design with that trace.

Since mitcad#4844 the trace also gives each element's transform (its
linear part and translation) and, for every copy of removed material
(by piece, place and element), its volume and the volume of it that lies
inside the body before the cut (`removed piece … of it inside the
body`). A copy at an edge like the one the features rounded lies wholly
in the body; a copy that lies partly outside it removes only that part.
This tells apart the two causes the reported faces allow: the copies'
faces were measured 0.04 to 0.40 mm off over faces of 1.8 to 39 mm²,
and a strip of about 0.3 mm over some 50 mm² at each of two copies is
about the 30 mm³ missing. If the copies lie wholly inside the body, the
removed solids are cut whole and the difference is in what the features
removed at their own place against what the file's copies remove
(compare the removed pieces' volumes with the file's change at item 64);
if a copy lies partly outside, the element's transform or the body at
that element differs from the file's.

**The cause is Fillet20 itself, not the copy** (mitcad#4844, the import
lab on dev at publish-dev-906, traced, with `--retry-bodies keep` and
`replace`: the same result). The copies lose nothing. The pattern's 7
elements are exact rotations of 45° about z with no translation. Each
copy of removed material lies wholly inside the body, and the copy
removes at every element what the features removed at their own place:
16.36 mm³ = 7 × 2.33 mm³, while the file's 46.44 mm³ = 7 × 6.64 mm³,
the file's change at item 64. So the missing 30 mm³ is 7 times the
4.31 mm³ that Fillet20 lacks against the file.

Fillet20 is a 1 mm fillet of 14 edges, 7 at each side of the chamfered
end of a rib where it meets a wall. Three of them are concave, along the
wall (29.0, 2.0 and 1.57 mm). Four are convex, around the chamfer (29.4,
2.04, 1.58 and 0.49 mm). Since mitcad#4830, a result taken only loosely
by its volume also has its faces measured, and Fillet20 falls back
(64 of 66 items parametric). C-Pattern10 then has no features to copy
("a patterned feature was not imported").

| definition of Fillet20 | the replay's state | the file's exact state before item 64 |
|---|---|---|
| all 14 edges at once (the file's item) | fails after 28 s: the rounding of the 29.4 mm edge between the chamfer and the rib's side is wider than the chamfer face, which it would take away, and the kernel cannot end it at the vertex on the wall's face beyond it (the corner's computation gives no result) | cut short when the item's 60 s were over (30 s of evaluation): not known |
| one tangent chain at a time (four fillets) | -2.33 mm³ against -6.64 mm³; 3 of 26 new faces off: a 12.9 mm² free-form corner face at the top of the rib's end 0.405 mm off, two 39.45 mm² roundings along the chamfer 0.042 and 0.29 mm off near it | the same |
| the concave chains alone | +11.6 and +12.2 mm³, a 61.7 mm² face 0.32 to 0.39 mm off | the same |

The replay's state before the item is 0.013 mm off the file's (355 faces
against 354, and roundings of earlier items built as B-splines where
the file has tori, cylinders and planes of the same areas). The chained
definitions give the same result on the file's exact state, so that
difference is not the cause. The cause is the rounding at the chamfered
corner. The file rounds the 29.4 mm edge wider than the chamfer and
takes the chamfer face away (the "rounding wider than a face next to
it, the face gone in the file's body" class of `f3d-undecoded.md`). It
ends that rounding where the wall's concave rounding runs. OCCT's
fillet cannot end it at that vertex, and building the chains one after
another leaves a different corner, 0.405 mm off and 4.31 mm³ short at
each place. To make it parametric, the fillet of all 14 edges has to
build in the kernel (a port patch). Its result is to be checked
against the file's state after item 64 (a change of -6.64 mm³, 354 to
366 faces). It is also to be checked whether that definition builds on
the file's exact state within the item's time. Both are mitcad#4990.

**What the rounding is, and where the kernel stops** (mitcad#4990, the
OCCT lab on the current port chain, on the file's own stored bodies
before and after item 64; mitcad#4981 found the same). The description
above is corrected here. The ten edges (the import's inputs; the
lengths above count the same edges) round, at each of the two mirrored
sides of a gusset, two tangent chains. A concave one runs along the foot
of a flat wall: along the floor, its foot rounding, then 29 mm up the
gusset's side, a cylinder of radius 27. A convex one runs along the
gusset's chamfer: its edges with that side and with the floor rounding.
Between the two chains the side is a strip that narrows from 5.35 mm at
the floor to 0.49 mm at the gusset's top (z = 40), where it ends at a
0.49 mm² triangle. The chamfer face stays in the file's result. The side
strip is what goes: in the file's body after the item it ends in a point
at z = 30.29, where the contacts of the two roundings meet. Above that
point the concave rounding touches the wall and the convex rounding
(an S-shaped section), and the convex rounding runs on to the top. The
file's change is -6.66 mm³ (DRAW's volumes), 354 faces to 366.

- **All ten edges at once** fail in 0.2 s on the file's own state, so
  the time of the item is not the cause. Both blends are computed, and
  then refused because they cross each other (`Failure_Intersecting`):
  their contacts on the side strip cross once, near z = 30.3. The
  kernel's check of convex and concave roundings that cross on a face
  between them, which hands such pairs to MitCad's build of the convex
  one first (`convexConcaveCrossBeforeLinkedEnds` of port patch 1780,
  `concave_after_convex` in `geometry/src/dressup.cpp`), does
  not take this pair. That check takes a crossing only within one
  radius of the short edge that joins the two chains' ends, here the
  0.49 mm top edge of the strip; this crossing lies 9.7 mm below it.
- **The convex chain first** (MitCad's order for such pairs) builds no
  valid body. Its contact on the side reaches the wall's edge at
  z = 35.57, and from there to the top the blend rolls on that edge and
  is cut by the wall. The result is open (the shells not closed), and
  the top triangle comes out with a negative area.
- **The concave chain on that result** stops at its first section, on
  the floor rounding next to the wall (`Failure_WalkOnEdge`, "the walk
  drags"). The convex blend has narrowed that face, and the contact there
  folds back.

So the file's rounding needs three changes in the kernel's fillet,
each a port patch: that check has to take this pair; the convex chain
alone has to build a closed body where its contact leaves the side
across the wall's edge; and the concave chain has to walk on the narrowed
floor rounding and then over the convex blend. Then the result has to be
checked against the file's state after item 64. This is mitcad#5016. The
lab case
`4990-gusset-wall-foot-and-chamfer-rounding-against-the-file` runs the
definition on the file's state before the item and measures it against
the file's state after it: the volume change, the face count and both
boolean differences.

**Port patch 5016** (mitcad#5016) makes two of the three changes; the
third was not needed. The check now also takes a crossing farther from
the joining edge when it lies on both chains' end pieces and is the only
crossing of their contacts there: all ten edges at once are reported as
overlapping (every contour faulty), and MitCad's fillet builds the
convex chains first and the concave chains on that result
(`concave_after_convex`). The convex chains alone now give a closed,
valid body (358 faces, -17.09 mm³): the cut of their end by the wall
kept the part of the top's edge with the wall that lies under the blend
and dropped the part towards the chamfer. The concave chains on that
result then build without any change (the earlier `Failure_WalkOnEdge`
was on the open body). In the OCCT lab, on the file's state before the
item, the result is valid with 366 faces (the file's 366), a change of
-6.647 mm³ against the file's -6.660 (DRAW's volumes), both boolean
differences 0.0000 mm³, and points sampled on the faces about the two
gussets lie within 0.0002 mm of the file's faces, both ways (lab case
`5016-gusset-wall-foot-rounding-after-the-chamfer-rounding`). Fillet20
and C-Pattern10 are to come in parametric with it (the design's row,
`tools/cli/f3d-designs/53790e1a.txt`, is checked by the bundle check).

**In the bundle checks** (mitcad#5147): with the patch every item of
the design comes in parametric, Fillet20 and C-Pattern10 included, and
nothing falls back. The row as first written was not run and failed in
every check of dev from bundle-dev-947 on, on what it asked beyond
that. Extrude2 and Extrude18 come in with their inputs inferred from the
history, not read. The patterned body comes in with 465 faces against
the file's 450 (one more before item 64, mitcad#4844; the other 14 not
yet traced). That body has over 300 faces, so the import's comparison
does not measure its surface deviation (`COMPARE_FACES` in
`core/import-replay/src/refs.rs`) and the row can give none. Its time
in the checks was 56 to 86 s against the row's estimated 30 s. The row
now holds these measures; their causes are mitcad#5150.

**Their causes** (mitcad#5150, from the trace of the bundle check's
import):

- *Extrude2 (item 4)*: its profile, a strip 2 mm wide from a circle of
  44.5 mm up to a short line under a circle of 103.7 mm (118.4 mm²), was
  made when the sketch's projected circle of the model's edge lay on the
  44.5 mm circle: the loop lists both circles' short arcs, piece 2 of 2 of
  the strip's two lines and the closing line. A later change of the model
  moved the projection to 30 mm, where it cuts the lines once more: they
  have three pieces where the file counts two, no set of the loop's,
  profile's or sketch's curves gave two, and the lines' second pieces
  then ran between the circles, so the decoded profile took the 29 mm²
  cell between 30 and 44.5 mm (one face more than the file's state) and
  only the history's other region sets gave the strip (inferred). Now a
  record whose cuts disagree with the file's count is numbered by the
  loop's curves less its linked curves that cut it where those give the
  count, and a loop that does not close as cut now but closes so without
  the linked curves' pieces is read that way, exactly
  (`profiles::tests::a_loop_cut_again_by_a_projection_that_moved_selects_its_strip`).
  A circle of the sketch's own is never left out so: only a projection
  follows the model.
- *Extrude18 (item 56)*: its profile is a body's face, a ring at 290 mm
  facing down, 1.5 mm wide between a hole of 103.5 mm and the ribs that
  stand out of it. The decoder found the face by its names in the file's
  state, but the point it gave it lay 0.4 mm inside the hole: the point of
  a planar face was found against its edges as polylines of 16 points
  each, which cut the hole's circle up to 2.3 mm short, and the middle of
  the band between that polygon and the ring's outside fell in the hole.
  No face of the replay passed through it, so the face was found only
  among the faces whose prism gives the history's change (inferred). Now
  the point found against the 16 points is tested against the edges
  sampled eight times finer (within 0.04 mm of such an arc), and where it
  does not lie in the face by them, a point is searched for along them
  (`NamedState::plane`,
  `tests::a_narrow_planar_ring_round_a_large_hole_has_its_point_on_it`
  in `mitcad-f3d-names`); the face's extrusion is the file's, read. A
  point that lies in the face by both stays the one the 16 points give
  (`tests::a_point_inside_by_the_coarse_edges_and_the_fine_ones_stays`):
  searched for along the fine points from the start, the point of a
  notched face in 5ef2dbd5 (the profile of a cut whose part in another
  component makes a 0.0043 mm step) moved to another stretch of the face
  that also lies on a coplanar face of the component stepped into; the profile
  resolved to that face, whose extrusion cuts nothing, and the step, the
  sketch on it and two later roundings came out otherwise (a bundle
  check's send-back).
- *The 14 faces*: Fillet20 adds the file's 12 faces (354 to 366, the
  replay 355 to 367). C-Pattern10 adds 98 where the file adds 84: in each
  of its 7 copies two of the rounding's faces of 10.265 mm² (whole in the
  original and in the file's copies) each come in as two, of 8.133 and
  2.132 mm², named as pieces of one face, on two rational B-spline
  surfaces of the same degrees, poles and bounds (their v ends meet
  within 0 mm). The join of faces on one surface leaves rational
  B-spline pieces apart (`same_surface` in `geometry/src/face_join.cpp`,
  mitcad#4833: a rounded thread's arcs), so each copy keeps them. Not
  fixed here: the pattern now joins the copies' pieces of one face again
  (`join_copied_pieces`, mitcad#5153), and the row's face difference is
  1; with over 300 faces it gives no surface deviation.

## Fillet-chamfer ranks 124 and 146: OffsetFaces1 on dev (mitcad#4763)

Ranks 124 and 146 (`98a29231` and `24523ade`, 88 items each) were
imported again in the import lab on dev after mitcad#4687 (publish-dev-877).
Both come in the same way:

| group | achieved / target |
|---|---|
| items parametric | 85 / 86 (2 skipped: two occurrence items) |
| parametric items checked against the file's history | 59 / 85 (the rest: 18 sketches, a datum plane, a component mirror, and 6 items suppressed in the file, which come in with their definitions: Thread1, 3 extrusions, 2 fillets) |
| suppressed items with their definition | 6 / 6 |
| feature inputs read | 64 (1 inferred: Fillet22, by its history state; 2 unknown: Chamfer3 and the suppressed Thread1) |
| sketches imported | 18 / 18 |
| fallback | 1 (OffsetFaces1, item 69) / 0 |

**OffsetFaces1 no longer goes across seams.** The item that mitcad#4691
traced cut its two cells of thickened faces (67.9 and 67.5 mm³) almost
wholly outside the body (`offset_across_seams`, `geometry/src/faceops.cpp`).
Since mitcad#4531 the import writes `carry_tangent` for every
`OffsetFacesFeature`, and the offset takes the route that carries its
tangent chain (`offset_faces_carrying_tangent`,
`geometry/src/offset_carried.cpp`). On both designs the chain is the
file's: the 10 chosen faces grow to 34 along z, with 74 roundings beside
them (66 by their names in 9 layers, 8 corner pieces). The roundings are
taken away one feature at a time, the last first: F70 (10 faces, 0.57 s),
F68 (22 faces with 2 facets, 0.46 s), F66 (8 faces, 0.40 s), and the foot
group F24 (33 faces with 7 corner patches, 1.1 s). The next group, F22 with
F18 (10 faces, the faces beside it grown by 15 mm), is refused by the
geometry kernel's face removal ("unable to remove the feature") after 37 s.
The item's minute then runs out ("the item's time was over before its
definition was evaluated"), and it takes the file's bodies. That removal is
mitcad#4786. The route across seams is not reached on this item.

**On the file's state.** The retry on the file's exact state before the
item (`--retry-bodies replace`) is not made after the item's time is
over (`Importer::give_up` in `core/import-replay/src/lib.rs`), so the
import cannot show whether the removal also fails on the stored body
of state 56. The replay's body before the item differs from that state
in the following places only. None of them lies at F22's and F18's
roundings:

- Fillet17 (item 22) now gives the file's face count (134 before Fillet18,
  as the file has). Its volume is 0.065 mm³ off (946161.045 against
  946161.110 mm³). The torus rounding where the pocket's lower step meets
  a corner rounding is 1.398 mm² against the file's 1.400 mm², and its
  four free-form faces are 12.744 against 12.741 and 12.742 mm². The two
  bodies split the torus and the free-form corner patch beside it at
  different places: the file's torus reaches z = 7.41, the replay's stops
  at z = 6.0. The faces lie on the same surfaces, within the import's
  geometric tolerance.
- The ball corners of F24 (seven faces of 6.283 mm²) are B-spline surfaces
  in the replay where the file has spheres, on the same places and of the
  same areas. That group is taken away whole.
- Fillet2 (item 33) makes one face more (207 against 206). It splits a
  free-form rounding of F33 at x 54 to 62, away from the pockets, as a face
  of 10.93 mm² plus another piece. That gives the replay's 376 faces
  against the file's 373 before the item, and 110 against 106 in the
  second body.

So the first point where OffsetFaces1 deviates is the kernel's refusal of
the F22 and F18 removal on a body that matches the file's state there.
The cells across seams are left for a ticket of their own: an Offset Face
without Tangent Chain on such pocket walls takes the same route.

## The turning sense about axes off the sketch plane and of two-sided revolves (mitcad#4779)

mitcad#4648 read a one-angle revolve's turning sense from the profile's
side of an axis in the sketch plane. Two cases stayed history guesses: an
axis that is a body's edge or face, or any other axis off the sketch
plane; and two-sided revolves, which kept mitcad#3975's fixed order (the
file's first side MitCad's second) whatever side the profile lies on.

**Where they occur.** Every revolve the files' data shows, without new
imports: the API reference dumps (358 designs: every design of the backup
corpus's index and the main corpus's dumped ones), the census' learning
dump (11.10.2026, 373 designs) and the reference models' dumps; the 15
designs (by content) of the two corpora with no dump were searched for
revolve records.

| Revolves in the dumps | Full turn | One angle, partial | Symmetric | Two sides |
|---|---|---|---|---|
| About a sketch line | 63 | 2 (in the sketch plane) | — | — |
| About an origin or construction axis | 42 | 3 (one design's join in three copies, in the sketch plane) | 1 | — |
| About a face | 6 | — | — | — |
| About an edge | — | — | — | — |

The learning dump has the same: its five partial one-angle revolves lie
about origin axes or sketch lines in the sketch plane, and none has two
sides. Of the 15 designs without a dump, three hold a revolve:
`f9d49409`'s #125 (a sketch line in the plane, read since mitcad#4648),
`c2d0f913`'s Revolve1 (about the origin Z axis) and `c388032e`'s
Revolve1, whose extents and planes the record scan does not show. The
reference models hold the one two-sided revolve (`rev_two_sides`, the
profile on the right of a line drawn up the Y axis). So no history state
of either corpus has a one-angle revolve about an edge, a face or an
axis off the plane, or a two-sided revolve to check the rule against;
`c2d0f913` and `c388032e` were to be seen on a traced import (the trace
line `import: revolve sense:` names the axis and the side found); both
turn out to be full turns, which have no sense to check ([*The two backup
designs' revolves*](#the-two-backup-designs-revolves-full-turns-mitcad4860),
mitcad#4860).

**The rule, in space.** The file turns its positive angle (a two-sided
revolve its first side) so that the profile moves toward the sketch's
normal (mitcad#4648; mitcad#3975: the reference models' one-angle and
two-sided revolves turn the same way). MitCad turns a positive angle by
the right hand rule about its axis's direction, which moves a region's
centroid `c` along `direction × (c − origin)`. Where that points toward
the sketch's normal, MitCad's positive angle is the file's; away from
it, its negation. For a line of the sketch plane this is mitcad#4648's
side of the line (the two agree term by term); for an axis off the plane
it is the component of the turn's motion along the normal.

**Read** (`import-replay/src/features.rs`, `revolve`,
`negated_turn_in_space`, `RegionSet::negated_turn_about`). An axis that
is not a line of the sketch plane (an edge, a cylindrical or conical
face's axis, a construction axis fixed where the file has it, an origin
axis or another sketch's line beside the plane) is resolved as MitCad
resolves it (its origin and direction, so the right hand rule goes by
MitCad's own direction, not the file's), and the selected regions'
centroids decide: all toward the normal, the file's angle as it is; all
away, its negation; read and tried first, the other a guess the history
check still picks (inferred). A two-sided revolve of two different angles
takes the same answer for its order: away from the normal (the reference
layout), the file's first angle as MitCad's second (mitcad#3975's order);
toward it, the file's order; read, the other order a guess. Where the
regions do not tell (on both sides, a centroid whose motion lies in the
plane, an axis that does not resolve), a one-angle revolve keeps the
positive angle first and a two-sided one mitcad#3975's order first,
neither read (a two-sided revolve was counted read there before). Two
sides of the same angle keep their order, read as before.

**Still missing.** A file's two-sided revolve with its profile on the
line's left, and a partial revolve about an edge, a face or an axis off
the plane, to check the rule on a history state. The rule's answer is
read for them, the other turn stays the guess the history check takes.

Tests: `a_one_angle_revolve_about_an_axis_off_the_sketch_plane_turns_toward_the_normal`
(`mitcad-import`: a rectangle turned about a cylindrical face's axis and
a construction axis, both 5 mm above the sketch, pointing up and down Y:
the negated and the plain angle, read, about the axis where the file has
it) and `a_two_sided_revolve_turns_its_first_side_toward_the_sketch_normal`
(the line drawn up: the file's first angle MitCad's second; drawn down:
the file's order; read both ways); `cli.f3d_rev_two_sides` (the reference
model, its inputs read) as before.

## Rank 125: a full round's halves on one cylinder (mitcad#4762)

Rank 125 of the fillet-chamfer class (`0974db2f`, 37 items) fell back at
Fillet10 (item 24). On dev at the start of this work it no longer does:
all 36 items with geometry come in parametric and verified, none retried
on the file's state, in 4 s. Fillet10 builds on the replay's own body
(earlier dev work; nothing here changed it), so the retry on the file's
state 18 that the ticket asked about has nothing to do: run with
`--retry-bodies replace` the import is the same.

**The first deviation** is Fillet9 (item 23, 79 faces before it, the
file's). The ticket took its edges for pieces of one edge rounded a face
per piece; they are not. Extrude7's end face is, in four places, a strip
1 mm wide between two sides (y 24.5 and 25.5), and Fillet9 rounds both
long edges with 0.5 mm: a full round, the strip used up. The kernel's
fillet builds two quarter cylinders of one axis there, each 0.811 mm²,
meeting along the strip's middle line (y 25, z 0); the file has one half
cylinder of 1.623 mm². That made 87 faces against the file's 83 (the
volume 0.0002 mm³ off), and 160 against 152 in the final body.

**Why the join left them apart** (`geometry/src/face_join.cpp`,
`same_surface_groups`). The join of faces on one surface after a fillet
(mitcad#1261) keeps two pieces of one rounding apart where, at an end of
the edge between them, two other faces meet that do not lie on one
surface (mitcad#4542: an edge across the rounding, where its contact
passes from one face of the body onto another). Here the middle line ends
where Fillet8's two tori, one on each side of it, meet. That edge runs
along the rounding, not across it, and the faces at its ends close the
rounding's ends. An edge along the rounding (a line along a cylinder's
axis, a circle round a torus's axis: `along_the_rounding`) no longer
counts for the rule. Two of the four pairs (x 16.41 to 17.60 and its
mirror) are now joined: 85 faces, and 155 in the final body.

**What is left** (mitcad#4850). The other two pairs (x 12.40 to 13.59 and
its mirror) are grouped, but the merge builds a face the checker refuses:
`BRepCheck_InvalidImbricationOfWires` on one, an unorientable face whose
wire is not closed on the other, its box reaching z -1, a face over the
other side of the cylinder. The import's trace now says this
(`geometry: the same-surface join is not valid: …`), and why two pieces
of one rounding stay apart (`geometry: rounding pieces apart (…)`, and
`faces on one surface left in pieces by the merge` or `refused`).

| rank | design | before | now |
|---|---|---|---|
| 125 | `0974db2f` | Fillet9 87 faces (file 83), final body 160 (file 152); items parametric 36/36 | Fillet9 85, final body 155; items parametric 36/36, features verified 27/27, inputs read 27/27, sketches 9/9 |

Tests: `geometry.join_full_round_middle` (a wall's half round in two
quarter cylinders whose middle line ends at a ridge of two planes: joined
into one half cylinder holding both names, valid, the same volume; with a
square end as before), `geometry.fillet_one_surface_roundings` (Fillet of
a wall's two top edges with half its thickness, and of an edge in two
pieces: one face each; one piece alone or two radii join nothing) and
`cli.f3d_full_round_strip` (the design: Fillet9 and Fillet10 parametric
and verified, nothing falling back or retried, the final body at most 155
faces).

## Fillet-chamfer ranks 151, 158 and 161 after the cusp profile fix: inputs found in an earlier state (mitcad#4812)

The three designs of mitcad#4691 (content ids `fc4f1709`, `de7b8b9d`,
`a9e82a9a`) in the import lab after its fixes: Extrude8 (item 50) is
parametric and verified with its profiles read in all three (the cusp
vertex widened, `widen_crossing_cusps`), and Fillet17 (item 33) now
too, its 32 edges proven by its history step.

**Inputs found in an earlier state** (`core/f3d-design/src/inputs.rs`,
`prove_dressup_edges`). Fillet17 rounds 32 edges between earlier
roundings; its step makes 16 free-form faces, each replacing the two
pieces (2.857 and 2.873 mm) of one chain between a torus and a cylinder,
and the step rule of mitcad#4691 proves all 32. Its 16 named inputs are
among them, but its 16 others do not resolve in the item's own state (a
face of the edge is not in it): the names found them only some states
earlier, as quarter arcs of 4.712 mm that the state before the item no
longer has, and their geometry vetoed the proof (the names and the step
disagreed), so the import guessed the edges (inferred). A found input
the step does not prove now counts against the proof only where the state
before the item has its edge (`vetoes_step`): one found in the item's own
state always has it there, one found only some states earlier may not
(its edge made again otherwise by an item between); one of another
component's history always counts. The import trace says, where the names
and the step disagree, which edges differ and between which faces
(`trace_disagreement`), and lists each step's treatment faces
(`trace_treatments`).

What is left, each with its first deviation:

| rank | item | first deviation | on the file's state | ticket |
|---|---|---|---|---|
| 151 | C-Pattern12 (item 137), the pattern of Extrude38, Extrude39 and Chamfer6 | on the replay's state C-Pattern11 (item 94) already found no copy of the extrusion it repeats reaching a body, and the file's state was brought in before it (Base7); C-Pattern12's chamfer copy at its fifth element touches the far edge of the hole's face, where the chamfer face would end in a point | the same chamfer fails on the file's state 466; without Chamfer6 no copy of Extrude38 reaches a body | mitcad#4911 |
| 158, 161 | Fillet34 (item 137), Fillet44 (item 191) | Mirror3 (item 128): its joined mirror is 0.041 mm off the file's state 452 (102 faces where the file has 106, four small planes of 0.003 and 1.734 mm² more), and the file's body is brought in | on the file's own body Fillet34 as named rounds 2.4 % less than the file (4797.3 against 4914.8 mm³, the file's new faces up to 0.655 mm beyond the replay's); with its tangent chain taken further two roundings of 9 mm meet in a face 7 mm wide; Fillet44 is wider than a face on the file's state after Fillet34 | mitcad#4910 |

In all three, from Extrude16 (item 79) on, one cylinder face that the
file keeps in 91 pieces (2150.4 mm² and 90 strips of 9.44 mm²) is one
face of 3000.4 mm² in the replay, the volume the same within 0.6 mm³; in
rank 151 the plate of Extrude33 (item 123) has one face fewer, its volume
exact.

Tests: `an_input_found_only_in_an_earlier_state_does_not_veto_the_step`
(`inputs::tests`: a proven piece agrees, an edge of the state the step did
not replace vetoes, a quarter arc the state no longer has does not, unless
it is of another component's history; the same edge by middle and
length), and `cli.f3d_cusp_profile_rounding_chain`
(`tools/cli/f3d-cusp-profile-rounding-chain-test.cmake`: rank 151 with
Extrude8 and Fillet17 verified and read, 137 of 142 items parametric).

## The far wall's corner before OffsetFaces1 is the file's own (mitcad#4912)

mitcad#4843 found that the offset carrying its chain removes the group
F18 with F22 cleanly at the second far wall of `98a29231` (and
`24523ade`), item 69 (OffsetFaces1), but never at the first. It took the
corner at the far end of that wall's side wall (x 115.76 to 118, y 43 to
45) for a deviation of the replay. The replay's body has two cylinder
faces there where the other three corners have one cylinder and a plane.
The trace listed a torus of F23 there as "only in the replay" from
Fillet3 (item 34) on.

The import was run in the import lab with the dressup dump
(`MITCAD_IMPORT_DRESSUPS_ITEMS` naming Fillet19 to Fillet18, items 20 to
24, and Fillet25, item 68). Each replay body was compared in DRAW (OCCT
lab) with the file's state after the item:

- Every face at that corner and at its mirror (y 83) was listed: surface,
  area and tight box.
- Every face of the whole body was matched by surface and box.
- The two bodies were cut from each other.

**No item deviates there.** After each of Fillet19, Fillet15, Fillet16,
Fillet17 and Fillet18 (states 11 to 15), and before OffsetFaces1 (state
55), the replay has the file's faces at that corner, the same in kind,
place and area.

- The file's corner is odd itself. Fillet19 (item 20) rounds only two of
  the four pieces of the first pocket's near-wall floor edge (the y 83
  half). Fillet15's rounding of 3 (item 21) is therefore one face at the
  y 43 corner, not two. Fillet18 (item 24) rounds that corner with a
  vertical rounding of 2 about (116, 45.03), which takes the chamfer's
  plane and cuts the rounding of 3 at x 116.485.
- So state 55 also has the cylinders of 7.7202 and 27.8399 mm² there,
  and the outline at 7 degrees to the side wall.
- The bodies differ only by micrometres. Their boolean differences have
  no volume. The areas of nine rounding faces differ by 0.001 to
  0.003 mm²: the torus of F23 is 1.3978 against the file's 1.4001 mm²,
  and the free-form corner patches are 12.744 against 12.742 mm². The
  boxes are within 1 µm.
- Fillet17's 0.065 mm³ is no material. It is how the free-form faces'
  volume is measured, as mitcad#4607 found on another design.

**Why the trace said otherwise.** `Importer::trace_face_difference`
(`core/import-replay/src/lib.rs`), which runs where the face counts
differ, matched faces only by surface and area within 1e-3 of the area.
The torus is 1.6e-3 apart, so it was listed as "only in the replay". The
file's torus was listed as "only in the file", with its stored box, which
reaches z 7.41. Now a face that the area match leaves over is matched to
the file's face left over that is the same face within the geometric
tolerance (`one_face_within`):

- the same surface;
- boxes meeting within the tolerance;
- areas apart by no more than a strip that wide along its outline.

The trace lists those pairs apart, "the same within the geometric
tolerance". Unit test: `a_rounding_ending_a_micrometre_short_is_the_file_s_face`.

**What is left.** The removal at the first far wall fails on the file's
own geometry, so its cause is in the removal, not upstream:

- On the replay's body before it (mitcad#4843's dump, 307 faces), the
  wall's group removed with a reach of 3 mm gives a body that checks as
  valid but has 134 mm³ added instead of 21 mm³ taken, and edges with a
  tolerance of 9.4 mm.
- The side wall y = 43 ends at x 115.757 on the rounding of 3, which is
  tangent to it there and is cut 0.73 mm further on by the vertical
  rounding of 2.

That continues in mitcad#4956.

| Group (`98a29231`; `24523ade` the same) | Achieved / target | Cause of the gap |
|---|---|---|
| the corner's faces as the file has them, Fillet19 to Fillet18 and before OffsetFaces1 | 14 / 14 (areas within 0.003 mm²) | |
| items whose result deviates at that corner | 0 | |
| trace: the corner's torus reported as only in the replay | no (before: from Fillet3, item 34, on) | |
| OffsetFaces1 parametric | 0 / 1 | the kernel's removal of the first far wall's group on the file's own geometry (mitcad#4956) |

## Fillet-chamfer ranks 151, 158 and 161: profiles of edited sketches (mitcad#4920)

The items of the three designs of mitcad#4812 (`fc4f1709`, `de7b8b9d`,
`a9e82a9a`) whose inputs were inferred or unknown, from the import lab's
traced runs on dev (ranks 158 and 161 are two versions of one design and
behave alike). Every extrusion among them was verified against the file's
state; what kept its inputs from being read was the mapping of the
profile's decoded loops onto the sketch's regions (`profiles.rs`).

| rank | items | features parametric | verified | inputs read / inferred / unknown | sketches |
|---|---|---|---|---|---|
| 151 | 142 (4 skipped: occurrences and inserts) | 96/97 | 94 | 93 / 2 / 1 | 41/41 |
| 158, 161 | 199 (7 skipped) | 134/136 | 126 | 125 / 8 / 1 | 56/56 |

**A closed curve whose every piece the loop lists** (`whole_curves`).
Extrude16 (item 79, all three) joins a ring between two circles of its
sketch. The inner circle carries 90 notches, and 90 projected arcs lie on
it between them. The ring's hole loop lists all 103 pieces of the inner
circle (the file's count) and the 90 arcs; the sketch's notches now cut
the circle into 180 pieces, no cutting set gave 103, and the records were
numbered by the 180 cuts: pieces 104 to 180 were missing, the even-odd
ray of 17 notches left the loop through a gap, and those notches were
taken for material (1416 mm³ more than the file's state). The extrusion
then took the guessed ring alone (inferred). Records naming every piece 1
to n of a closed curve now name that whole curve; the arcs lying on it
are walked once (`curves::uncovered`), the loop closes, and only the ring
is selected, exactly.

**A gap closed along the sketch's own curves** (`along_curves`).
Extrude33 (item 123, rank 151) extrudes a plate whose bottom line was
deleted and drawn again under a new id after the extrusion was made, and
whose left side has two short lines drawn over its ends. The short lines'
ends met the side's ends, so the deleted line's gap had one loose end, was
not closed, and the inputs were unknown. A piece lying on another piece of
its loop now has no ends of its own to close; the gap is closed with a
line, and as that line runs along the bottom line the sketch has now, the
loop is closed by the sketch's own curves and the selection stays exact.
Where no curve of the sketch runs along such a gap the selection stays
inferred (mitcad#4267).

What is left, each with its first deviation (none of these items deviates
from the file's state; the replay's first deviation stays at item 137,
mitcad#4910 and mitcad#4911):

| rank | item | why not read | ticket |
|---|---|---|---|
| 151 | Extrude27 (item 110) | its loop lists a line from the circle's centre as piece 2 of 2; the line was lengthened past the arc of radius 82 to radius 85 after the profile was made, and a deleted line (x = -53 mm) cut it then; the loop's remaining curves still cut it into 2, so the stub between radius 82 and 85 is taken for piece 2, and the gap is closed by a chord at radius 85 that runs along no curve of the sketch | mitcad#4983 |
| 158, 161 | Extrude43 (item 125) | four curves of its profile are cut into another number of pieces than the file counts (5 against 4, 3 against 2 twice, 1 against 3): the sketch was edited after the profile; no reading closes its loops | mitcad#4983 |
| 158, 161 | Extrude44 (item 127) | its second profile's two sides were deleted after it was made; closed with lines where they were, it encloses no region of today's sketch, and the result equals the file's state without it | mitcad#4983 |
| 158, 161 | Extrude28 (item 103) | suppressed in the file: no state to verify against; its loop lost a curve, closed with a line along no curve of the sketch | mitcad#4983 |
| 158, 161 | Extrude53, Extrude54 (items 165, 169) | after Mirror3 (item 128), whose joined mirror is 0.041 mm off the file's state (mitcad#4910): their results come within the file's only by their faces; Extrude54's extent goes up to that body | mitcad#4910 |
| 158, 161 | GeometricRelationship1, 2 (items 152, 196) | the relationship rows find each side's geometry by its frame where the file places the occurrences, which counts as inferred | mitcad#4985 |

From Extrude16 on, the stored body has a cylinder face in 91 pieces (2150.4
mm² and 90 strips of 9.44 mm²) where the replay has one face of 3000.4 mm²,
with the same volume. The file's profile is the ring above: its inner side
runs along the inner circle and the 90 arcs lying on it, and the file keeps
an edge wherever the loop passes from one curve to the next. The sketch's
region of the ring has one boundary along the circle (curves lying on one
another bound it once), so the extrusion's side is one face. In rank 151
the plate of Extrude33 has one face fewer (22 against 23, its volume
exact); its sides also have lines lying on one another (the left side and
the two short lines over its ends, the bottom in two collinear lines), the
likely place of the missing edge, which the runs here did not single out
(mitcad#4984).

Tests: `profiles::tests::a_closed_curve_whose_every_piece_the_loop_lists_is_whole`
(a ring whose inner circle has three notches and three arcs on it, its
pieces listed 1 to 3 of 3 where the notches cut it into 6: only the ring,
exactly), `profiles::tests::a_gap_closed_along_the_sketchs_curves_selects_exactly`
(a plate whose bottom line was drawn again: exact; without that line:
inferred), and `cli.f3d_cusp_profile_rounding_chain` (rank 151: Extrude16
and Extrude33 with their profiles as decoded; 95 items' inputs read, 1
inferred, none unknown).

## Fillet-chamfer ranks 151, 158 and 161: records numbered before the sketch was edited (mitcad#4983)

The four profile items mitcad#4920 left (`fc4f1709`, `de7b8b9d`,
`a9e82a9a`), read from the traced runs' records (`profile loop`,
`profile record`) and the sketches' curves. Each profile was made before
its sketch was edited, so that its records number pieces as the sketch was
cut then (`profiles.rs`).

**Rank 151, Extrude27 (item 110): read.** Its loop is `c21 2/2, c18 2/3,
c17 2/3, c19 2/2` and a record of a deleted curve (`? 2/3`). c19 and c21
are lines from the circle's centre at 165° and 195°, 85 mm long; c17 and
c18 are one arc of radius 82 drawn twice. The loop's curves cut each line
into the file's 2 pieces at that arc, piece 2 the stretch between radius
82 and 85, and the arcs' piece 2 of 3 runs between the lines. The deleted
curve was an arc of radius 85 cut by the two lines into 3 pieces: it was
drawn again under a new id (c0, from 153° to 207°, which the lines still
end on). Closed with a chord at radius 85, the loop was inferred, and the
history's check took the two regions between the arcs (65.6 mm² each,
split by the line along the x axis) from the file's state, not from the
profile. The rule: where no reading closes the loops of a profile that lost
curves, each loop's gaps (as many as it has records of deleted curves) are
closed by those curves drawn again: the piece of a curve of the sketch the
loop does not list, which the loop's curves cut into the record's count,
the piece the record names running from one end of the gap to the other
(`readings`, `select`, `drawn_again`); copies of a curve are one piece, and
a gap two different pieces could close is not read. Here c0's piece 2 of 3
closes the band between the arcs, and its two regions are selected
exactly. (The ticket's reading, a deleted line at x = -53 mm cutting the
lines, is not the file's: the line there, c15, is the side of an obround
the sketch has, and its piece 2 of 3 does not join the gap's ends. An
earlier version of this rule read the lines' pieces every way and took
that wedge, 503.8 mm² twice, as exact; the history's check refused it,
which is how the band was found.)

**Ranks 158 and 161, Extrude44 (item 127): read.** Its first profile, a
2 x 3 mm rectangle, selects its region exactly. Its second profile lists
two lines 2 mm long (c0, c1) and two records of deleted curves (`? 2/3`
twice), its sides. The sketch has no region there now: closed with lines
where the sides were it encloses no region's inside point, its curves
bound none, and it fell to the curve-overlap rule, which found nothing
(unknown). A profile older than its sketch's last edit whose named curves'
box (whole curves, so that the deleted ones between their ends lie within
it) meets no region's boundary and lies in none (`encloses_no_region`, on
the regions' sampled outlines, `RegionView::rings`) selects nothing, where
another profile of the item selects regions. The selection is the
rectangle, exactly; the file's state equals the result without the second
profile (3.9e-6).

**Ranks 158 and 161, Extrude28 (item 103): not determined by its records.**
Its second loop is `? 1/1, c7 1/1, c8 1/1`: c7 an arc of radius 85 from
-90° to -12.5°, c8 an arc of radius 22.5 about (70, 0) whose end meets
c7's. The deleted curve, whole in the file (1 of 1), joined c7's other end
(0, -85) with c8's (83, 18.4). Nothing tells its shape (a line, or the arc
of 85 round the other way): no curve of the sketch runs along either (the
arc of 85 is there only from 12.5° to 90°, c30), and the item is
suppressed, with no state to compare. The loop stays closed with a line
where the curve was, inferred. The readings above find none of the sketch's
curves drawn again in its place (a reading closing a sliver of 0.3 mm²
between c7, c8 and the line at y = -19.05 is refused: the loop's curves cut
that line into 4 pieces, not the record's 1).

**Ranks 158 and 161, Extrude43 (item 125): not determined with one piece
per record.** Its four outer loops are four profiles; two read exactly
(the 1 x 1 mm square at the frame's corner and the top of the frame). The
other two:

- `c23 2/2, c8 2/4, c24 1/2, c21 2/2, c44 2/3, c26 3/4, c26 2/4, c28 1/1,
  c20 2/2, c22 1/2, c32 1/1`, the U of a frame 1 mm wide (its bottom and
  right arm) whose bottom right corner the arc c8 cuts. The counts are
  those of an arc of radius 85.6 to 86.5 mm: c44 (y = -39.94, from x = 75.7)
  is counted in 3 pieces, which only an arc crossing it between x = 75.7
  and 76.2 gives, and c20 (x = 75.2) and c21 (y = -39.94) in 2, which only
  an arc that crosses neither gives. The arc is 85 mm now: it crosses c21
  at x = 75.03 and c20 at y = -39.62 and no longer reaches c44, so the U is
  two loops today (the bottom closed by the arc between c23 and c21, the
  right arm by the arc between c20 and c26), and the profile's one record
  of the arc would have to be two stretches of it; c26 3/4 and c44 2/3 name
  pieces between the arc and c44 that no longer exist. No reading of one
  piece per record closes; this loop counts as complete today (every
  record numbered) though its pieces do not close.
- `c41 2/3, c39 2/3, c8 2/3, c9 2/3`, a pocket between two vertical lines
  (c39, c41) above the arc. When the profile was made the lines reached
  the line c9 at y = -19.05 (its piece 2 of 3 between them); they were
  shortened to y = -20.59 and joined by a new line c40 there, and c9 is no
  longer cut at all (piece 2 of 1). Taking each line's pieces, two readings
  close along curves of the sketch: above the arc, its top along c40 (25.4
  mm², which the file's state fills), and below it, its bottom along c44
  (13.3 mm²). Only the direction the records walk their pieces (`reversed`)
  tells them apart, and the gap is no deleted curve's (c9 is still in the
  sketch), so the rule above does not apply.

Follow-up: mitcad#5027 (a record read as consecutive
pieces where the sketch's edits moved a cut, and the records' walking
direction).

Tests: `profiles::tests::a_gap_a_deleted_arc_left_is_closed_by_the_arc_drawn_again`
(the band of Extrude27 in cm: exact with the arc drawn again, also drawn
twice; without it not exact, the line across the lines closing no gap),
`profiles::tests::a_profile_that_encloses_no_region_any_more_selects_nothing`
(Extrude44's two rectangles: exact; the second alone selects nothing, and
with a region around both it goes by its curves, not exact), and
`cli.f3d_cusp_profile_rounding_chain` (rank 151: Extrude27 with its
profile as decoded; 96 items' inputs read, none inferred or unknown).

## Fillet-chamfer ranks 151, 158 and 161: faces on one surface the file keeps apart (mitcad#4984)

From Extrude16 (item 79) on, the stored body of `fc4f1709`, `de7b8b9d` and
`a9e82a9a` has the cylinder of the ring's hole in 91 faces (one of 2150.4
mm² and 90 strips of 9.44 mm²) where the replay has one face of 3000.4
mm², the volume the same; every later item's trace shows the 90 faces
(`faces before it: the replay's [..., 638, ...], the file's [..., 728,
...]`). In rank 151 the plate of Extrude33 (item 123) has 22 faces against
the file's 23, its volume exact. The profiles are those of mitcad#4920: the
ring's hole runs along the inner circle and 90 projected arcs lying on it
between 90 notches, and the plate's left side is a line with two short
lines drawn over its ends, its bottom two collinear lines. The file keeps an
edge wherever the loop passes from one curve to another lying on the same
surface.

The replay cannot keep those edges, by MitCad's own rule: faces on one
plane, cylinder, cone, sphere or torus that meet along an edge are joined
into one face holding all their names, so that a face is never left split
because the sketch had its curve in pieces (mitcad#1261). Two steps take
the edges away:

- The sketch region keeps one of two pieces lying on each other (the
  overlap check of `Arrangement::drop_degenerate`, `core/sketch/src/regions.rs`:
  a projected spline before another curve, then the lower curve id), and
  pieces of one curve that meet only each other join again. Where the arcs
  end at the notches the region still has a vertex there (the notch lines
  meet the circle), and the extrusion a side face for each piece.
- The extrusion joins its side faces on one surface
  (`detail::join_same_surfaces`, `geometry/src/face_join.cpp`, called by
  `joined` in `geometry/src/extrude.cpp`), and the join joins them again
  with the target's faces on that surface after the operation (`boolean`
  in `geometry/src/boolean.cpp`, after OCCT's own merge,
  `SimplifyResult`). This is the step that removes the edges the file
  keeps: kept by the region, they are joined here.

Keeping the file's edges would need the extrusion to keep a side face per
curve where the loop passes from one curve to another on the same surface,
and the join after a boolean to leave those faces apart: against
mitcad#1261's rule for every body, imported or drawn, and the faces of
every other extrusion whose profile has curves on one another would change.
That is the owner's decision; until then the replay's bodies have fewer
faces there than the file's, with the same volume and shape, and later
items that name those faces resolve to the joined face (it holds every
piece's name). Which of the plate's edges the file keeps (the left side's
or the bottom's) was not singled out: the import lab is out of use; the
traced import of rank 151 (`MITCAD_IMPORT_TRACE`) lists both bodies' faces
for Extrude33.

Test: `geometry.profile_curves_on_one_surface`
(`geometry/tests/test_profile_curves_on_one_surface.cpp`): a ring whose
hole runs along a circle across six notches' mouths and six arcs lying on
it has one face there holding the twelve pieces' names, alone and joined
onto a tube of the same bore (one bore face from the tube's bottom to the
ring's top); a plate whose left side is three lines on one another and
whose bottom is two collinear lines has one face per side.

## Fillet-chamfer ranks 158 and 161: Mirror3 from the features' mirror (mitcad#4910, mitcad#4978)

Mirror3 (item 128 of `de7b8b9d` and `a9e82a9a`) mirrors Extrude43, a
join, and Extrude44, a cut through what Extrude43 adds, with their
extents computed again. The mirror of features made its copies in the
order the features were picked, so the cut's copy came first and reached
nothing: 84 mm³ more than the file's state 452, exactly what Extrude44
removes. The import then took the guess of a joined mirror of the body
(its inputs not decoded), 0.041 mm off the file's state with four small
planes fewer, and a base feature brought the file's bodies in after it.
A pattern's or mirror's copies of features now go in timeline order
(`core/model/src/features/pattern.rs`, `timeline_order_4910_tests`), so
the join's copy comes before the cut's, as in the file.

The narrow test on the stored designs,
`cli.f3d_mirror_features_order.<content id>`
(`tools/cli/f3d-mirror-features-order-test.cmake`), asks for Mirror3
parametric and verified from the features' mirror, not the joined body
guess, without a retry on the file's state, and for no base feature that
brings the file's bodies in after it. It runs in the bundle check (the
import lab is out of use). If it fails with Mirror3 verified but the
file's bodies brought in, the four small planes and the cylinder's
3.7 mm² are the faces to compare with the file's state 452.

Fillet34 (item 137) and Fillet44 (item 191) continue in mitcad#4960.

## Fillet-chamfer rank 151: C-Pattern12 checked on the file (mitcad#5040)

mitcad#4896 fixed C-Pattern12 (item 137) of `fc4f1709` on a synthetic
plate (`geometry.chamfer_hole_rim_across_rib`): the pattern finds a copy's
rim on every piece of a split face it keeps (`CopyNames::widened`,
`core/model/src/features/dressup_copies.rs`), and `band_wall_ends`
(`geometry/src/dressup.cpp`) ends the two bevels of a copy across a rib on
the rib's walls. The file itself was not imported with the fix. The
design's narrow test, `cli.f3d_cusp_profile_rounding_chain`, kept passing
in every bundle check after the merge with its summary of 137 parametric
and 1 fallback, and its output where another change failed it shows
C-Pattern12 still falling back with "no copy of Extrude38 reaches a body": the message
of the definitions without the bevel, tried last (mitcad#4911), not the
first failure.

`cli.f3d_cusp_profile_rounding_chain` now runs the import with
`MITCAD_IMPORT_TRACE` and prints C-Pattern12's own trace lines where the
item is not as the test expects: each definition tried, why it failed and
its retry on the file's state. Its first run in a bundle check named the
cause:

- **Nothing upstream deviates for it.** The definition with all three
  features fails with "Chamfer6 at element 4: chamfer failed", and the
  retry on the file's own state 466 fails with the same words. The cause
  is the bevel itself, on the file's exact geometry.
- **Both arcs are found.** Element 4's copy of the bevel takes three
  edges: the rim's arc on the underside's piece `#0#0`, and its arc on
  piece `#0#1` in two edges. The chains end against the rib's two walls
  and the copy's hole end face. So mitcad#4896's first part works on the
  file.
- **The kernel refuses one arc's bevel.** The bevel of the arc on `#0#1`
  is wider than that piece, so it would take the piece away, and it cannot
  meet the rib's wall beyond it: the geometry kernel leaves a corner open.
  The file bevels both arcs, each bevel ending on the walls' planes.
- **The message shown is not the cause.** "No copy of Extrude38 reaches a
  body" is the last of the other definitions, the ones without the bevel.

Why the end-plane route (`wall_end`, `band_wall_ends`) did not take these
ends is not yet traced (`MITCAD_TRACE_END_PLANES`); that, and the fix of
the bevel in `geometry/src/dressup.cpp`, are mitcad#5077.

The design's row in `f3d.corpus_designs`
(`tools/cli/f3d-designs/fc4f1709.txt`) says what it is to give when that
is fixed, and is out of the test until then:

- every item parametric but the four that only place a component's
  copies, C-Pattern12 included;
- C-Pattern11 (item 94) after its retry on the file's state
  (mitcad#4911);
- the inputs of Extrude16 and Extrude33 (items 79 and 123) read since
  mitcad#4920, Extrude27's (item 110) still inferred (mitcad#4983);
- the final bodies within the geometric tolerance, with the file's face
  counts: the bore's 91 pieces and the plate's extra face are the file's
  splits (mitcad#4984).

Meanwhile `cli.f3d_cusp_profile_rounding_chain` asks for 137 of 142 items
parametric and C-Pattern12 falling back for that cause, its retry on
state 466 failing at element 4's bevel.

## Fillet-chamfer ranks 158 and 161: Extrude43's profiles walked as their records say (mitcad#5027)

Extrude43 (item 125 of `de7b8b9d` and `a9e82a9a`) has four profiles; two
read exactly (mitcad#4983). The other two were made before their sketch
was edited, and no reading of one piece per record closes them. The
records also tell the way the loop walks each piece (`reversed`: against
the curve's own direction), which the readings did not use; the profile
rules now do (`profiles.rs`, `select_walked`, `walked_ways`, `closings`),
for a profile with no record of a deleted curve whose other readings do
not close:

- Every record that the cuts of the loop's own curves number as the file
  counts is its numbered piece, or the piece of the record next to it on
  its curve (see *The U of the frame read* below). Any other record is any
  of its curve's pieces among the sketch's curves, or nothing.
- Each piece is walked as its record says. Where pieces meet, one arrives
  and the next leaves; a place where two arrive or two leave is no loop of
  the file's.
- A gap (a piece arriving where none leaves) is closed by a stretch of one
  curve of the sketch from that end to a loose start, passing no other end
  of the loop: along a curve the loop names whose records the loop's cuts
  do not number as the file counts, walked the way they walk it (the
  record read as more than one stretch of its curve), or along a curve the
  loop does not name, one such stretch for each record read as nothing.
  Never along a curve the loop's cuts number as the file counts: its
  pieces are where the file has them. Nor so that the loop then walks
  the whole of a curve its records name: they count it in more than one
  piece and name a part of it (a circle cut in two whose loop names piece
  2 of 5 is not the circle with its other half added).
- Every reading that closes so must select the same regions.

**The pocket above the arc** (`c41 2/3, c39 2/3, c8 2/3, c9 2/3`). c39
and c41 were shortened to y = -20.59 mm and joined by a new line c40;
c9 is no longer cut. Read as each of the lines' pieces, the pocket closes
above the arc along c40 (25.4 mm², which the file's state fills) and below
it along c44 (13.3 mm²). The arc's record (numbered by the loop's cuts,
piece 2 of 3 between the lines) walks the arc one way; the lines' records
walk the right line up and the left one down in the loop as the profile
was made. Above the arc these walks chain end to end; below it the arc
and the right line both arrive at their crossing. The pocket above the
arc is the one reading, if the decoded records walk the pieces so.

**The U of the frame** (`c23 2/2, c8 2/4, c24 1/2, c21 2/2, c44 2/3, c26
3/4, c26 2/4, c28 1/1, c20 2/2, c22 1/2, c32 1/1`). The arc is 85 mm now
and cuts the U in two. A loop whose pieces do not close, where a record
counts its curve in more than one piece and no cuts of the sketch give
that count (the arc, c20 and c21 here), no longer counts as complete:
before, its pieces were numbered by today's cuts and selected as they
fell, exactly. (The `.sldprt` import's loops of whole curves count one
piece each and stay as they were, mitcad#2930.) The walked readings read
the arc's one record as one of the two stretches that close the U's
bottom and its arm, the other closing its gap along the arc; the arc's
record read as nothing, both gaps close along it. Every such reading
selects the bottom and the arm inside the arc (the file's state fills the
bottom strip, 67.6 and 8.0 mm², and the arm above the arc, 4.7 mm²); the
corner beyond the arc is no reading's, as the outer lines' records are
numbered by the loop's cuts and close no gap. Records naming pieces that
no longer exist (c26 3/4, c44 2/3) are read as another piece of their
curve that another record names (counted once), or, where the loop's cuts
do not number them, as nothing.

The narrow test, `cli.f3d_mirror_features_order.<content id>`, asks for
Extrude43 parametric, verified and its inputs read (since the U of the
frame is read, below). Where it fails it prints from the traced import
(`MITCAD_IMPORT_TRACE`, kept in the test's work folder) item 125's lines
`profile loop` (a
record walked against its curve marked `<-`),
`profile readings ... walked as their records say` and `profile readings
walked as their records say select different regions`.

Tests: `profiles::tests::a_pocket_whose_top_moved_is_read_the_way_its_records_walk`
(the pocket in cm: above the arc exactly; the arc walked the other way,
below it; every record walking forward, not exact) and
`profiles::tests::a_band_its_arc_now_cuts_in_two_closes_along_the_arc`
(an L band whose corner arc now cuts it in two: the bottom and the arm
inside the arc exactly; with the outer right line walked the other way, not
exact). Two older tests whose loops lack a side the sketch still had now
drop that side from the sketch too, as the walked readings close a gap
along it.

## Fillet-chamfer rank 158 on dev: the two roundings at the channels' ends left (mitcad#5017)

Rank 158 of the fillet-chamfer class (content id `de7b8b9d`, link 33 of
the class's chain; rank 161, `a9e82a9a`, is the same design and imports
alike). The coverage run of 8.12.2026 gave 188 of 199 items parametric,
4 fallbacks (Chamfer2, item 11; Fillet34, item 137; Fillet43, item 186;
Fillet44, item 191) and 7 skipped. On dev of 15.12.2026 the narrow test
`cli.f3d_floor_loop_roundings` (mitcad#4960) passes with 190 parametric,
2 fallbacks and 7 skipped, the replay first deviating at item 137:

- Chamfer2 (item 11) is parametric and matches the file's state (it lies
  before the first deviation). The same chamfer of rank 151 came in on dev
  in the same days (mitcad#4896); the commit that brought it was not
  singled out (the import lab is out of use).
- Fillet43 (item 186, three roundings in turn) is parametric, as round 19
  of mitcad#343 left it (item 99 and port patch 1011, in
  `f3d-rounds-4.md`). Why it fell back in the coverage run was not traced:
  that run keeps no item table.
- Fillet34 and Fillet44 fall back to the stored bodies: their roundings run
  on past the channels' ends through slotted end walls 1 mm thick, which
  the kernel's fillet does not do (it ends them against the end wall, -2.4 %
  of Fillet34's change). The geometry of both items was measured on the
  stored states (mitcad#4960, mitcad#5026; the section below).

The seven skipped items are named and pinned by mitcad#5057 (the section
*Fillet-chamfer rank 161: the earlier version on its own test*): the five
occurrence and insert items (65, 68, 113, 117, 144), which place
occurrences and build no geometry; the tangent relationship (item 121),
which does not hold where the file places the occurrences; and the
assembly context of a component of another design (item 133).

**Where the design stays (owner's decision of 15.12.2026, mitcad#5061).**
The file's ends of Fillet34 are its fill run on past the end and merged
with the body. The straight end (the outer rounding) is built since
mitcad#5061 (`filled_on_past_ends`). The rib-side end turns the section
about the rib's end and cuts the rib's far face, on the other side of a
rib 1 mm thick; by the owner's decision it is not built until a second
case of such an end shows how it is made, and Fillet34 takes the file's
stored body until then. Fillet44 falls back after it. Its file result is
not a rounding of its two edges alone: the file's state after it also
runs Fillet34's straight ends 0.134 and 0.006 mm further into the start
wall and cuts the start wall's tops beside the slot down to them, faces
that hold neither of its edges, so no fillet of its edges on the state
before it matches the file within the 0.01 mm tolerance. Its kernel
failure there (the rounding of 10 wider than the torus face beside its
edge, mitcad#5061) is therefore not this design's limit, and it has no
ticket of its own. The design's final count is 190 of 199 parametric, the
two fallbacks those of the decision, pinned by
`cli.f3d_floor_loop_roundings` and `cli.f3d_floor_loop_roundings.a9e82a9a`.
(Since 0.97.0 Fillet44 is parametric and verified, 191 of 199: *Fillet44 of
ranks 158 and 161 builds* at the end of this file.)

## Fillet-chamfer ranks 158 and 161: roundings whose fill runs on past the end (mitcad#4960, mitcad#5026)

Fillet34 rounds the floor's edges with the outer wall and with a rib 1
thick along two channels (radius 9). Each channel ends at a wall 1 thick
whose slot reaches up to the floor, right in front of the balls. The faces
and edges of the file's stored states before and after the item (456,
457) show what the file builds there (file coordinates; the +y side):

- The outer rounding's cylinder runs on straight past the end wall's
  front (x 75.2) to the block beyond a 1 mm gap (x 77.2). It is cut by
  that block, the outer wall of radius 85, the end wall's back, the
  slot's side and the end wall's front. Those faces lose their tops down
  to the cylinder (z -8.7147 at the slot's side, 3 mm from the contact
  line). A ball rolling on there would reach 6 mm into the end wall.
- The rib-side rounding ends at x 75.2 in a horn torus of 9 by 9: its
  section turned about the vertical line where the rib meets the end
  wall's front, (75.2, 20.94). The torus cuts the rib's far face (y 19.94,
  on the other side of the rib from the rounding), whose top drops from
  the floor at x 66.26 to z -12.357 at x 76.2. It also cuts the inner
  block's face across the 0.89 mm gap behind the rib.
- At the channels' start end the start wall's front covers the slot up
  to the floor (the slot stops 0.7 to 0.9 below it), and the file's
  roundings end against it, as OCCT's do.

So the file's end is the rounding's fill run on and merged with the
body, which cuts faces the rounding does not touch. That is not a
rolling-ball rounding. OCCT's fillet ends the roundings against the end
wall: -117.5 mm³ for the two channels, the deviating faces up to 0.655 mm
off. Fillet44 (radius 10, on two edges of the start wall's slot top) adds
a cylinder of radius 10 and three B-spline faces in the slot's top. It
also cuts the start wall's front beside the slot and the slot's sides down
to Fillet34's cylinders, which then run on 0.134 and 0.006 mm into the
wall. This is the same class.

Building such an end needs a construction outside the rolling-ball walk:
the fill merged by a boolean, or a generalised cut by the faces beyond
that cuts them down instead of growing them. That was put to the owner
(mitcad#5061).

The straight end is now built (mitcad#5061): a fillet on concave edges
runs its fill on along the edge's line past an end where the floor goes
on through the end wall and both walls go on behind the run, as
`carried_on_past_ends` does for convex edges since mitcad#4266
(`filled_on_past_ends` in `geometry/src/dressup.cpp`; see "A concave
rounding run on past its end" in
`core/model-api/src/reference/dress-ups.md`). That gives the outer rounding's end.
The rib-side end, the section turned about the rib's end through a rib
1 mm thick, is not built: the rib's material stops behind its plane at
the end wall's back, so that end keeps the kernel's. Fillet34 therefore
still falls back, and so does Fillet44 after it, pinned by
`cli.f3d_floor_loop_roundings`. By the owner's decision (15.12.2026) the
turned end is not built yet: it waits for a second case that shows how
such an end is made, and the item takes the file's stored body until
then.

The first traced import with the rule showed it was not reached: the
kernel fails each of Fillet34's edges at its size, because the end wall's
front does not reach across the rounding's section where the slot opens
it. `past_narrow_faces` then ends the rounding on the end wall's plane
(`ended_on_end_planes`, extent 1.5 or 2.2), and `filled_on_past_ends` was
only tried after a build at size. The result was the same as before,
4797.3 against 4914.8 mm³. The rule is now also applied to the rounding
built that way (`filled_on_where_built`). In the cleared body the start
end, where the kernel may still fail, is ended on its plane as before.

In the bundle check, Fillet34's own result was still 4797.3 mm³, so the
straight ends were not built yet. On the design the four edges fail
together and are built one at a time (`groups_apart`), each through
`past_narrow_faces`. Which check of the rule refuses the outer ends is
not known: the check's log does not say, and no traced run of the
import was made. Every exit of the rule now names itself under
`MITCAD_TRACE_END_PLANES`, so a traced import shows it. The test
`cli.f3d_floor_loop_roundings` accepts Fillet34's own result from
4797 to 5031 mm³: the roundings ended against the end wall as now, and
the straight ends once built. In the same check, a design's floor
ribs rounded with 10 against a box's walls, on a body of 900 faces,
went past its item's time share (61 s against 60 s). Its concave
roundings end where the ribs stop and are ended on end planes, so the
rule probably ran booleans on the whole body at each end before refusing
it. Points just past the end, behind both planes, are now classified
first, and an end where a face's wall stops is refused before any
boolean.

Fillet44's one-edge definition (the slot top's edge with the concave torus
of 31 by 5) was said not to finish in its time. The import trace of
mitcad#4960 shows that it does finish: evaluated ahead on a worker, it
took 37.5 s against its share of 20 s, and the item's time was over by
then, so the definition counted as not evaluated. Run alone on the file's
state 491 (`mitcad-rounding-specs`), it fails in the kernel: the rounding
of 10 is wider than the torus face beside the edge, which it would take
away, and cannot meet the faces beyond it. A longer share would not make
the item parametric. The file's state 492 also differs from 491 beyond
the item's edges: Fillet34's cylinders run on 0.134 and 0.006 mm into the
start wall, and the start wall's tops beside the slot are cut down to
them (z -8.7147), faces that hold neither of Fillet44's edges.

The traced import of mitcad#5061 shows why the one-edge definition gives
nothing in the item's time. With `tangent_chain` set, the edge
`(15)|(26)` takes in its tangent neighbour `(106)|(15)`, so the
definition is the two-edge one again. Definition 1 failed in 34.2 s and
definition 2 took 38.3 s, both evaluated ahead on workers, each past the
20 s share. All that time goes into recovery builds, none of which
succeeds:

- the kernel at size: wider than the torus face `(26)`, cannot meet
  `(131)`, `(74)` and `(72)` beyond;
- `over_narrow_faces` on the body with the narrow faces continued: the
  kernel cannot end the rounding at the chain's two end vertices (a face
  round the vertex has no other edge there);
- `ended_on_end_planes` at the ends on the start wall's plane x 6.2, with
  extents 1.5, 2.2 and 3, on the plain body and on each continued body:
  the same error at both ends, or the corner's computation gives no
  result.

A longer share would only let them fail. Even a rolling-ball rounding
built there would not meet the file's state 492 within 0.01 mm. That
state also has Fillet34's cylinders run on 0.134 mm into the start wall,
and the wall's tops cut down to them. This is the merged fill that the
owner's decision of 15.12.2026 leaves for a second case. The item stays a
fallback.

## Other chain link 21: a text whose font is not installed (mitcad#5030)

A small bearing design (content id `11d7acd2`, 28 items) cuts a text
0.01 mm deep into its shield along a circle (Extrude4, item 17). The
text's font belongs to another system and is not installed where the
import runs: the substitute font laid the letters out with other widths
and other shapes, the cut removed another volume than the file's state
holds, and the item fell back (mitcad#4196 only named the missing font
in the note). [The file's own letters](#texts-drawn-with-the-files-own-letters-mitcad3875)
were taken only for an installed font, matched contour by contour within
2 % of the text's height; a substitute's letters stand too far away for
that.

A text whose font is not installed now takes the file's letters too
(`in_order_counterparts` in `sketch/own_glyphs.rs`):

- the outlines of the state's edges in a letters' plane that lie about
  the substitute text (within twice the text's height plus a quarter of
  the text's extent) are split into letters' pieces: each outline that is
  no counter with the counters directly in it;
- the glyphs, in the text's order, each take as many pieces as their own
  contours make, the pieces taken in their order along the line through
  the substitute glyphs' middles; within a glyph each piece goes to the
  contour at its place (relative to the glyph's middle) and each counter
  to the counter at its place in the piece; every count must agree and
  every area be within a factor of three of its counterpart's, else the
  text is left as it is;
- the outlines then go into the substitute glyphs' frames, as for an
  installed font: the text laid out again gives the file's letters (along
  a path exactly: the letters are placed by their advances), and the
  item's note says "their font not installed".

The cut and paste after it (CutPasteBodies1, item 21) names no body to
cut, and the file's own records of it say the body to cut is missing and
that the item was solved from cached geometry: a body cut from another
design, which mitcad#4045's route ("A cut and paste from another design"
in [the grid-unit section](#grid-unit-designs-pastes-aligns-counts-and-start-faces-mitcad641))
is to take. Why that route was not taken here is not known from the
stored data; the trace now says which of its conditions fails
(`import: CutPasteBodies1: not bodies cut from another design: …`).

The bundle checks from bundle-dev-945 on still had both items falling
back, and their traces of this design showed the two causes:

- Extrude4's text reads clockwise round a circle of 8 mm on its outside
  (from the circle's -x side up, above its path), and that circle is no
  construction circle. The replay laid the substitute text out
  counter-clockwise from the circle's x axis, on the inside: its letters
  crowded together there, and the file's letters, some 8 mm away, were
  not found about it ("the file's letters not found in those planes").
  The cut's floor, 0.01 mm deep, then stood 0.010 mm off the file's state
  because the letters were in the wrong place: it was not noise within
  the import's geometric tolerance.
- CutPasteBodies1's state adds two equal bodies, and no body record names
  either ("state 36 adds [] kept in the design and [two] not"): the
  design keeps the body pasted under the record of the component that
  Body->Comp3 moved it into.

Ranks 134 to 136 (`d03dcc34`) are another save of this design with the
same history, and mitcad#5104 (link 24) takes both causes. This
design's row (`tools/cli/f3d-designs/11d7acd2.txt`) stays out of the test
until that link's Extrude4 comes in parametric.

Tests: `own_glyphs_tests.rs` (a substitute font's "38" along an arc,
narrower letters and other counters, takes the file's letters in order
and lays them out again exactly; a missing counter, a letter too many and
a letter far smaller leave it as it is; places along the glyphs' line),
and the design's row in `f3d.corpus_designs`
(`tools/cli/f3d-designs/11d7acd2.txt`, every item but the empty base
feature parametric).

## Fillet-chamfer rank 161: the earlier version on its own test (mitcad#5057)

Rank 161 (`a9e82a9a`) is the earlier version of rank 158's design
(`de7b8b9d`), and the two import alike (mitcad#4960): on dev of
15.12.2026 the later one imports 190 of 199 items parametric, Fillet34
(item 137) and Fillet44 (item 191) falling back, 7 skipped. By the
owner's decision of 15.12.2026 (mitcad#5061) the rib-side end of Fillet34,
its section turned about the rib's end and cutting the rib's far face, is
not built until a second case of such an end appears: Fillet34 stays the
file's stored body in both versions, so neither can be fully parametric
(191 of 199 at best). Its straight outer end and Fillet44 (whose
one-edge definition runs out its time share) go on in mitcad#5061 with
the merged route that carries a rounding's fill on past its ends.
`cli.f3d_floor_loop_roundings` takes the first version found,
the later one when both are there, so the earlier version now has a test
of its own, `cli.f3d_floor_loop_roundings.a9e82a9a` (the same script with
`-DDESIGN=a9e82a9a`; since mitcad#5992 a part of
`tools/cli/ctests/f3d-floor-loop-design.cmake`). Both now also pin the seven skipped
items: five occurrences and inserts (they place occurrences of components
and build no geometry), Feature1 (item 121), a tangent relationship that
does not hold where the file places the occurrences (its faces 0.36 mm
into each other right after it and 6.55 mm apart at the end, so holding
it would move and turn an occurrence away from the file's placement),
and Context1 (item 133), the assembly context of a component of another
design. A passing run lists the skipped rows in its last line.

## The two backup designs' revolves: full turns (mitcad#4860)

mitcad#4779's rule (the file turns a positive angle, a two-sided
revolve its first side, so that the profile moves toward the sketch's
normal) had no history state to check it on; the two backup-corpus
designs without an API dump that hold a revolve, `c2d0f913` and
`c388032e`, were left "not seen yet". Their records, read without an
import (the design stream's revolve fields in `revolve_fields`'s layout,
the angle parameter and the axis group's selection):

| Design | Item (from 0) | Operation | Axis | Sides | Angle |
|---|---|---|---|---|---|
| `c2d0f913` | Revolve1, 13 | cut | the origin Z axis | one (symmetric 0, two sides 0) | `360.0 deg` (2π stored) |
| `c388032e` | Revolve1, 20 | join | a line of the profile's own sketch (the axis selection names the profile's sketch; that sketch lies on a construction plane), so in the sketch plane | one (symmetric 0, two sides 0) | `360.0 deg` (2π stored) |

Both are solid, project-axis 1, and neither design holds another revolve
(one `Revolve` record each, no `AgainstAngle` parameter). A full turn has
no turning sense: `revolve` in `import-replay/src/features.rs` counts a
one-angle turn of 2π with the symmetric flag 0 as read without asking the
regions' side (no `import: revolve sense:` trace line is written for it),
and the result is the same body whichever way it turns. So neither design
can confirm or refute the rule, and nothing in the replay changes.

**Still missing**, as before: a file's partial revolve about an edge, a
face or an axis off the sketch plane, and a two-sided revolve with its
profile on the line's left. No design of either corpus, the census'
learning dump or the reference models holds one.

## Fillet-chamfer ranks 151, 158 and 161: report tables and the design test's time (mitcad#4920)

The three designs after mitcad#4920's profile fixes, read from bundle
check output (the import lab is out of use). Rank 151 (`fc4f1709`) comes
from `cli.f3d_cusp_profile_rounding_chain` on dev, whose counts it asks
for, and its import trace. Ranks 158 and 161 (`de7b8b9d`, `a9e82a9a`) come
from the import reports of bundle-dev-954b. That check carried this
ticket's first round, and also mitcad#4983's branch, which is not on dev.
Rank 151's projections come from its row's report of an earlier check that
day. Placements and sketch planes have no count of their own in the
report: their rows give what the report and the trace show.

| group | rank 151 | rank 158 | rank 161 |
|---|---|---|---|
| placements | 16/16 captured positions inside 8 components of other documents placed | 3/3 occurrences where the file places them (Feature1, a tangent the file does not hold there, skipped) | as rank 158 |
| visibility | 42/42 hidden as in the file, 0 otherwise | 59/59, 0 otherwise | 59/59, 0 otherwise |
| features parametric | 96/97 (C-Pattern12 falls back) | 134/136 (Fillet34, Fillet44) | 134/136 (Fillet34, Fillet44) |
| feature inputs read | 95/96 (1 inferred, 0 unknown) | 129/134 (5 inferred) | 129/134 (5 inferred) |
| sketches imported | 41/41 | 56/56 | 56/56 |
| sketches on the file's plane | 47/47 traced, the components' sketches included (39 on faces found by their names, 7 on construction planes, 1 on a profile) | not traced | not traced |
| linked curves as projections | 2271/2297 (26 kept as fixed reference geometry) | 2408/2443 (35 fixed) | 2422/2443 (21 fixed) |
| suppressed items with their definition | none in the file | 1/1 (Extrude28) | 1/1 (Extrude28) |

What is left of the items mitcad#4812 listed:

- Extrude16 (item 79) is read and verified in all three, so the ring's hole
  is taken whole. `cli.f3d_floor_loop_roundings` and its `.a9e82a9a` test
  now ask for it in ranks 158 and 161, as the cusp test does in rank 151.
- Rank 151: Extrude27 (item 110) is inferred (mitcad#4983).
  C-Pattern12 (item 137) falls back (mitcad#5077).
- Ranks 158 and 161: Extrude28 and Extrude43 (items 103 and 125) are
  inferred (mitcad#4983, mitcad#5027). GeometricRelationship1 and 2 (items
  152 and 196) are inferred too (mitcad#4985). Extrude54 (item 169) is
  verified, but its inputs are inferred (mitcad#5183). mitcad#4910 gave its
  cause as Mirror3's deviation, and that deviation is gone since
  mitcad#4978. Extrude53 is read. Extrude44 was read in that check, which
  also carried mitcad#4983's branch.

The face splits after Extrude16 and Extrude33 are mitcad#4984's (the
section above).

**The design test's time.** `cli.f3d_cusp_profile_rounding_chain` took 129
to 217 s in every bundle check from bundle-dev-935 on where it ran on a
cluster node. Every run over 5 minutes (307 to 461 s) ran on the machine of
the run while the check's other tests filled it. The traces of
bundle-dev-964 (on that machine, 361 s) and of an earlier run on a node
(186 s) give each item the same import time within about 10 %: C-Pattern12
30.0 against 26.1 s, C-Pattern10 14.5 against 15.6 s, C-Pattern7 10.8
against 11.1 s, Sketch1 9.8 against 10.7 s, Fillet7 8.9 against 9.8 s.
The wall clock on the full machine was 2 to 2.8 times that: C-Pattern12
took 68.7 s of the wall clock. Other long tests double there in the same
way (`cli.f3d_edit_reported`: 181 s on a node, 401 s there; see
`tools/testrun/README.md` on runs at a high load). So no step of the import
became slower. The largest step is C-Pattern12's retry on the file's state
466. There, each of the eight other definitions of its two extrusions
(`with_other_profiles`) is first evaluated on its own, to see whether it
changes the extrusion's own bodies (`changes_own_bodies`, about 2.7 s each
on a node), and all eight do. Those 21 s go away when mitcad#5077 makes the
pattern's first definition give the file's state. Both design tests now
keep the import's report beside them in the build tree
(`f3d-cusp-profile-rounding-chain.txt` and `.json`,
`f3d-floor-loop-roundings-<content id>.txt` and `.json`), and the cusp
test keeps its trace (`.trace`), whose items give their import time and
their wall-clock time.

## Rank 125: the full round's other two pairs (mitcad#4850)

After mitcad#4762, two of Fillet9's four full rounds (rank 125,
`0974db2f`) were joined into the file's half cylinder; the other two pairs
of quarter cylinders (x 12.40 to 13.59 and its mirror) were grouped, but
the merge built a face the checker refused: two wires both outer on one,
a wire not closed in the parameters and a face reaching over the other
side of the cylinder on the other.

**A first guess, not the cause** (`geometry/src/face_join.cpp`,
`on_reference_surface`). Before OCCT's merge, the join puts each piece of
a group on the first piece's surface: its edges' curves mapped onto that
surface, the period taken from an edge it shares with a piece placed
before, here the middle line. The piece was placed only where the middle
line's two curves agreed within a fixed 1e-5 in the surface's parameters,
whatever the edge's tolerance; they need to agree within twice the edge's
tolerance now (at least 1e-5 mm, measured on the surface in millimetres),
and an edge's placed curve is a second curve (a seam) only where it lies
half a period or more from the one it has there
(`geometry.join_full_round_middle` has these cases). That change alone
left the design as it was: 155 faces in the bundle check.

**What the traced run shows.** `cli.f3d_full_round_strip` now runs the
import with the trace and prints the join's lines when it fails. In the
traced run all four pairs are placed on their first quarter's surface
(none is left on its own), and each is placed alike: the first quarter
spans u 0 to π/2, the second -π/2 to 0, the first cylinder's u 0 runs
along the middle line at the top of the round, and `across_the_seam`
moves the two quarters to 2π to 5π/2 and 3π/2 to 2π, each by exactly one
period. The two pairs that are refused have the same spans (to nine
digits) and the same v ranges as the two that join, mirror images of each
other. One refused pair at x 12.40 to 13.59 gives two wires both outer;
its box is the half cylinder's (z -0.5 to 0). The other, at x -13.59 to
-12.40, gives a wire not closed in the parameters, and its box reaches
z -1, the far side of the cylinder (its axis at z -0.5, radius 0.5). That
is a face whose curves span more than one period: one edge's curve lies a
period away from the rest of its wire. So the placing is not what differs
between the pairs; it is in OCCT's merge (`ShapeUpgrade_UnifySameDomain`)
of pieces placed alike.

**Where it most likely breaks (not yet confirmed).** With no seam among
the pieces, the merge looks for an origin of u (`FindCoordBounds`): each
piece's span of u over its edges that stay (the middle line left out),
sampled at five points. Two spans are one interval only where they
overlap or touch exactly. Where the second quarter's end arcs end even
one rounding step (1e-15) short of where the first's begin, it finds two
intervals and takes their union for the whole period. It then calls
MitCad's patch 0680, `RelocateContoursNotWinding`, and where that does not
succeed it assumes a seam (`ReconstructMissedSeam`), which matches the
second finding. The spans traced so far are the faces' bounds with the
middle line in them (-7.1e-15 and -1.8e-15 on one refused pair, exactly 0
on the other and on the pairs that join), too coarse to tell. The test
now also prints each piece's span over its edges that stay, in full
precision, and the refused face's wires edge by edge (`geometry: wires of
the joined face …`, `geometry: wire <n> edge …`), so the next failing
run names the edge. A run with only that test was refused within this
work (one send-back run per bundle check). If the gap is confirmed, the
fix belongs in OCCT's merge: intervals that meet within the coordinate
tolerance it already computes (`CoordTol`) are one interval. That needs a
port patch, which this ticket does not claim.

**What the traced bundle check of 16.12.2026 shows (not the guess
above).** The check's log (bundle-dev-977) gives the refused faces' wires
edge by edge. Neither fault is in the search for an origin of u.

- x 12.40 to 13.59, wires nested wrongly: each quarter ends at the corner
  where its edge along the side wall (y 24.5 or 25.5, z -0.5) meets the
  cross-section at x 12.5505 on an edge of about 1e-13 mm (v from 2.2e-16
  to -3.0e-14), flagged degenerate, whose ends are one vertex. In one
  quarter the merge kept that edge in the wire; in the other it went
  straight from the edge before it to the edge after it through their
  common vertex, and the tiny edge was left as a wire of its own (the
  joined face: wires of nine edges and of one). This is the fault
  mitcad#5044 found too, and its `with_loose_loops_in_wires` puts such a
  wire back into the face's other wire at its vertex.
- x -13.59 to -12.40, a wire not closed: the face the merge built holds
  one quarter's edges and the middle line, joined from its two edges into
  one: the second quarter was not joined to it. Its wire runs at u 0 to
  π/2 except the middle line, which lies at u 2π, a period away; hence
  the wire not closed in the parameters and the box over the far side of
  the cylinder. The quarter's own edges read after the merge (three at u
  0.64 to 1.57, four at 6.28 to 7.85, which mitcad#5044 read as a wire
  jumping a turn before the merge) are not what went into it: the merge
  writes the curves of the edges it keeps in place (mitcad#4925), so
  after it they show the joined face's curves. Before it, the trace's
  spans have both quarters on one turn (u 0 to π/2 and -π/2 to 0, each
  moved by `across_the_seam` by exactly one period, which moves every edge
  of a piece). So `periods_aligned` (mitcad#5044) may find nothing to move
  here; what keeps the second quarter out of the merged face is not yet
  shown. This pair too has the 1e-13 mm corner edges at x -12.5505, and
  the two pairs that join may not; that is the difference to check first.

The refused join's trace now prints each piece's wires as they went into
the merge (captured before it, `a piece of it as it went into the merge`),
and the test prints the join's trace while the body is not yet the file's,
so the next bundle check's log shows the input of the merge for the
second pair. This branch's change works beside mitcad#5044's, not against
it: it places more pieces on the first piece's surface (an edge's curves
agreeing within its tolerance) and keeps one curve for an edge whose two
curves are less than half a period apart, which is what `periods_aligned`
needs (it takes a group only where all pieces are on one surface, and
links pieces that meet on one curve); neither moves what the other set,
and the two branches merge without a conflict.

| rank | design | before | now |
|---|---|---|---|
| 125 | `0974db2f` | Fillet9 85 faces (file 83), final body 155 (file 152); items parametric 36/36 | unchanged: Fillet9 85, final body 155 (target 83 and 152) |

Tests: `geometry.join_full_round_middle` (also the wall's two quarter
cylinders drawn from the top, both seams on the middle line, with a ridge
and a square end; and the middle line's curve on one quarter moved 2e-5
along it under a tolerance of 5e-5, with the seams on the middle line and
at the sides: joined into one half cylinder, valid, the same volume) and
`cli.f3d_full_round_strip`, which asks, as before, for at most 155 faces
and no other difference from the file's body (it asked for the file's 152
in bundle-dev-977 and failed with 155: the two pairs above are not yet
joined), and prints the join's trace while the body is not the file's.

**The cause, from the traced bundle check (bundle-dev-983's log of
`cli.f3d_full_round_strip`).** Both refused pairs have, in each quarter,
the corner edge of about 1e-13 mm, flagged degenerate, both its ends one
vertex (as the pieces went into the merge, u,v from (5π/2, -3.2e-14) to
(5π/2, 0) on the first quarter at x 12.5505, and (5π/2, 1.035) to itself
on the first quarter at x -12.5505); the two pairs that join show none in
the trace. OCCT's merge (`ShapeUpgrade_UnifySameDomain::IntUnifyFaces`)
takes a tenth of its shortest boundary edge's length in the parameters as
its tolerance (`CoordTol`, at least 1e-7): with that edge, 1e-7. Where the
middle line ends (x ±12.4 and ±13.5), the first quarter's end arc ends at
u 2π + 3.18e-7 and the second's starts at u 2π - 3.18e-7 (each within its
vertex's tolerance; the middle line's curve lies at 2π exactly): 6.4e-7
apart, more than 1e-7. Its wire builder then does not go on from the one
quarter's arc to the other's, takes the removed middle line for a seam
(`ReconstructMissedSeam`), runs along it and back into the first quarter:

- At x -13.59 to -12.40 the walk started away from that vertex, so it
  built one quarter and the middle line (both its edges joined into one,
  at u 2π while the rest of the wire was relocated to u 0 to π/2): the
  wire not closed in the parameters, the face over the other side of the
  cylinder. The edge that breaks the wire is the second quarter's end arc
  at x -12.4 (from (-12.4, 25, 0) to (-12.5181, 24.7, -0.1)), which the
  builder did not take after the first quarter's.
- At x 12.40 to 13.59 the walk started at that vertex and closed there
  (the end of a wire is found within half a period), so both quarters came
  in; but at the corner (12.5505, 24.5, -0.5) the builder went from the
  edge before the tiny edge straight to the one after it through their one
  vertex, and the tiny edge closed a wire of its own (two wires both
  outer).

Both quarters' spans of u (3π/2 to 2π - 2.7e-15 and 2π to 5π/2) are also
two intervals to `FindCoordBounds`, so the merge takes their union for the
whole period and calls port patch 0680's `RelocateContoursNotWinding`,
which gives up on any degenerated edge; without one it succeeds, as for
the two pairs that join.

**The fix** (`geometry/src/face_join.cpp`, `without_edges_going_nowhere`).
Before the merge, the join leaves out of each piece of its groups an edge
that goes nowhere: flagged degenerated, both its ends one vertex, its
curve within that vertex's tolerance of its start all along (a pole's
degenerated edge runs along the pole and stays). The piece is the same
face; its wire goes from the edge before straight on to the edge after
through their one vertex. The merge's tolerance is then a tenth of the
pieces' real edges, the end arcs' 6.4e-7 is within it, the relocation of
0680 goes through, and no wire of one tiny edge is left. No port patch,
and nothing moves: the pieces keep their curves.

**What the bundle check of 16.12.2026 shows (bundle-dev-989).** Fillet9
has the file's 83 faces: no face count of it in the trace, every pair
joined, two edges that go nowhere left out of each of the two pairs that
had them, no join refused. Fillet10 (item 24) makes 154 faces where its
history state has 152, and the final body has 154. Those two faces are
Fillet10's own: an earlier report of the design, where Fillet9 fell back to
the file's stored body (its state exactly), has Fillet10 parametric and
verified and the final body 154 too. Fillet10 added 70 faces on the replay
with two pairs in quarters, 71 now, 69 in the file. They are mitcad#5267.

| rank | design | before | now |
|---|---|---|---|
| 125 | `0974db2f` | Fillet9 85 faces (file 83), final body 155 (file 152) | Fillet9 83 / 83; Fillet10 154 / 152 and the final body 154 / 152 (mitcad#5267); items parametric 36/36 |

Tests: `geometry.join_full_round_middle` adds the wall whose quarters each
have a degenerated edge of 3e-14 at their side corner of the square end
(both ends one vertex) and whose curves end 3.2e-7 into their own quarter
at the middle line's ends under a tolerance of 1e-6 (with a ridge or a
square end, the seams on the middle line or at the sides): joined into
one half cylinder, valid, the same volume, no degenerated edge left on
it. `cli.f3d_full_round_strip` asks for no face count of Fillet9 other
than its state's (83), and for the file's 152 faces in the final body
with no difference from the file's body; until mitcad#5267 it allows 154
with only that difference, and then prints Fillet10's faces against its
state's and its replay's trace lines. The design's row
(`tools/cli/f3d-designs/0974db2f.txt`) has a face difference of 2.

## Rank 125: Fillet10's two roundings in two pieces each (mitcad#5267)

With mitcad#4850, Fillet9 (item 23 of `0974db2f`) has the file's 83
faces, but Fillet10 (item 24, parametric and verified) made 154 faces
against its history state's 152, and the final body 154 against the
file's 152 (the volumes within 2e-7). The two faces are Fillet10's own:
with Fillet9 on the file's stored body Fillet10 made 154 too.

**The two faces.** Fillet10's trace (`faces of the replay's body` against
`… of the state's body`) differs only in its B-spline faces: four of
0.116 mm² and two of 0.231 mm² where the state has four of 0.231 mm². Two
of the state's faces are two pieces each in the replay, on two of the
four mouths: Fillet10's rounding along the edge between a post's side and
Fillet9's half cylinder (`F25:fillet(E{F13:side(c30)|F24:fillet(…F22:side(c10[c13,c15])}#0)}#0)`
and its mirror on `F13:side(c29)`), where its tangent chain runs over the
half cylinder's end. That edge is two edges, split where the full round's
middle line ended, and OCCT's fillet makes the rounding in two pieces
(`#0`, `#1`), each on a B-spline surface of its own (degree 2 by 8, 3 by
9 poles, rational), along v 1.7 to 2.49115 and 2.49115 to 3.28229.

**Where the replay departs.** The rounding builds two pieces where the
file has one face, and the join of faces on one surface leaves them apart
(`geometry: two pieces of one B-spline surface left apart (other
surfaces, …)`), though they are pieces of one rounding face that go on
from one another along v (mitcad#4936): their rows at the joint meet
within 1.1e-12 mm with u mapped linearly, 1e-11 rad between their
normals. `spline_goes_on` asked for the same knots along u within 1e-9,
and the two pieces' ranges of u are 0 to 0.791145 and 0 to 0.791148: OCCT
gives each piece's sections a range of u of its own. A B-spline's knots
mapped linearly leave its surface as it is (a rational quadratic arc over
0 to 0.791148 is the same arc over 0 to 0.791145).

**The fix** (`geometry/src/face_join.cpp`). `spline_goes_on` compares the
knots along u over each piece's range (the ranges mapped linearly onto
each other) and the joint's rows at u mapped so;
`on_joined_spline_surface` maps each later piece's knots along u onto the
first piece's range (the ends exactly the first's) before joining the
surfaces along v, and maps its edges' curves on it the same way (each
curve as a B-spline over its edge's range, its poles mapped, which keeps
its parameters). No port patch; the pieces' surfaces are not changed but
for their parameters along u.

| rank | design | before | now |
|---|---|---|---|
| 125 | `0974db2f` | Fillet10 154 faces (state 152), final body 154 (file 152) | Fillet10 152, final body 152 (373 edges), no difference from the file's body; items parametric 36/36 |

Tests: `geometry.join_spline_rounding_pieces` adds the bar whose round's
second piece runs over u 0 to 1.000004, and over 0.5 to 2.5, where the
first runs over 0 to 1: joined into one face, valid, the same volume.
`cli.f3d_full_round_strip` (unchanged since mitcad#4850) passes: the final
body the file's 152 faces, no face-count line of Fillet9 or Fillet10, and
the row `tools/cli/f3d-designs/0974db2f.txt` has no face difference.

## Fillet-chamfer ranks 158 and 161: an extrusion up to a body apart from its sketch (mitcad#5183)

Extrude54 (item 169 of `de7b8b9d` and `a9e82a9a`) was parametric and
verified but its inputs counted as inferred, and it took 3.6 s where
Extrude53 (item 165) takes 0.2 s. The cause is not Mirror3 (item 128,
since mitcad#4978 within 4e-6 mm of the file's state) but the extent's
reading. Extrude54 joins a ring (1593.6 mm², two loops: a circle and a
circle with a flat) to the body below its sketch, up to a body: the
body above, which a split (item 167) parted from it at z = -28.2 mm. The
ring's sketch lies at z = -38.2 mm, so the body lies wholly 10 mm ahead
of the profile (it reaches from 10 to 33 mm along the sketch's normal).
The file stores the extent's solution byte as not the nearest
(`isMinimumSolution` false), which the import read as `through`: up to the
body's far side. The file's own result ends at the body's first face: its
change is 15936 mm³, the ring's area times 10 mm, its end face the plane
z = -28.2 mm of the ring's area (the original application's records of
the items, `analysis/f3d-api-ref/` in mitcad_testfiles). So the first
definition, through the body to z = -5.2 mm, did not give the file's
state, and the other solution, tried next as a guess ("Up to a body, the
other solution too", `f3d-rounds-1.md`), did: verified, inputs inferred.

The records hold two extrusions up to a body, both with that byte false
(it is false on nearly every extent up to an object the file writes): this
one, whose profile starts apart from the body and which ends at the
body's first face, and mitcad#4068's seal, sketched on a knob's top face,
which runs through the wall under it to the wall's far side. An extent up
to a body whose bounding box lies wholly on one side of the sketch's
plane, farther from it than the import's geometric tolerance (0.01 mm,
mitcad#224), is now read up to the body's first face
(`first_face_of_body_apart` and `body_apart` in
`core/import-replay/src/features.rs`); the far side stays as the guess
after it. A profile on, inside or across the body keeps the decoded far
side, as mitcad#4068 has it. With it the first definition is the file's:
the extent is read (its object, and its side from where the body lies,
mitcad#4068), and Extrude54's inputs are read.

| Group (`de7b8b9d`; `a9e82a9a` alike) | Achieved / target | Cause of the gap |
|---|---|---|
| Extrude54's extent object and side read | 1 / 1 | |
| Extrude54 verified with the first definition | 1 / 1 (expected; checked by the bundle's run of the design tests) | |

Tests: `features::tests::a_body_apart_from_the_sketch_is_reached_at_its_first_face`
(a body 10 to 33 mm ahead of the sketch, and behind it, is apart; one
the profile starts on, touching within the tolerance, or across the
plane is not), and the row check of Extrude54 in
`cli.f3d_floor_loop_roundings` and `cli.f3d_floor_loop_roundings.a9e82a9a`
(parametric, verified, the profiles as decoded, its inputs `read` in the
import's report).

## The foot patches grown under their edge on the floor (mitcad#5018)

mitcad#4956 left vertices of 2.4 to 2.9 mm at the far walls' foot corners
of `98a29231` (and `24523ade`), item 69 (OffsetFaces1), in the body the
removal of the foot roundings (F20 with F23 and F24) leaves for the next
group, F18 with F22. They were taken apart in the OCCT lab on mitcad#4843's
dump of that body (307 faces). The dump of the body before the foot
roundings' removal (`MITCAD_OFFSET_DUMP`) needs an import run, which this
round could not make (the import lab is out of use), so the input of that
removal was not looked at.

**Where the corner is left open.** All four foot corners have such a
vertex, not two: 2.88 mm at the first far wall's corner with the side wall
y = 43, 2.44 mm at its corner with y = 83 and at both of the second
wall's. At each corner the foot patch, a B-spline piece between the foot
rounding along the far wall's chamfer and the rounding between the
chamfer and the side wall, meets the side wall and the floor. On the
patch's own parameters its edge on the floor is its iso line u = 0, where
it is tangent to the floor, while its edge on the side wall runs on past
that line to u = -2.94, the end of the growth the removal gave it: the
patch was grown under its edge on the floor, and the growth lies on the
floor (the row of poles at u's end has z = 4). The floor cut the grown
patch at u = 0, the side wall at the growth's end, and the vertex closing
the face's boundary bridges the two ends (2.2 to 2.3 mm apart). The line
u = 0 meets the side wall's plane at the right corner, (156.92, 83, 4) at
the second wall.

**The fix: no growth across a tangent side.** The geometry kernel's face
removal grew each face next to the gap across all four sides of its
parameter range. Port patch 5018 does not grow a face across a side
bordered wholly by edges along which it runs on tangentially into a face
that stays: there the kept face goes on from it, and the growth would lie
on it. A synthetic pocket shows it: vertical corners rounded 3, then the
floor edges 2, the side wall's foot rounding with its two corner pieces
removed. With analytic faces it comes away (33.7 mm³ taken) with and
without the patch. With the far walls' foot roundings as B-splines, or
every face, it was refused at the kernel's own reach, and at a reach of 4
it kept tolerances of 1e-3 mm and more (the far walls' B-splines also
taking 36.1 mm³): the design's symptoms. With the patch it comes away as
the analytic one, tolerances 5e-6 mm. The OCCT lab's shared set (359
cases) is otherwise the same with and without the patch.

Not shown on the design: whether the foot patches' edge on the floor is
wholly theirs with the floor in the input (the patch keeps a side grown
where one of its edges there meets a face being removed), and so whether
the corners now close within the geometric tolerance. The patch stands on
its own: the foot patches are not periodic, so mitcad#4956's change of the
growth of periodic faces does not reach them. OffsetFaces1 also needs the
next group, F18 with F22, which is mitcad#4956's (its rounding starting at
its seam); the narrow test `cli.f3d_plate_feet_rounding` asks for
OffsetFaces1 parametric and verified once both are in, not before.

| Group (`98a29231`; `24523ade` the same) | Achieved / target | Cause of the gap |
|---|---|---|
| foot corners whose vertex is found and measured on the dump after the foot roundings' removal | 4 / 4 (2.88, 2.44, 2.44, 2.44 mm) | |
| foot corners left open by a growth on the floor, found | 4 / 4 (the side wall's cut ends at u = -2.94, the floor's at u = 0) | |
| synthetic case of the cause removed right with the patch | 6 / 6 runs (3 bodies, 2 reaches; before: 2 refused, 2 with tolerances of 1e-3 mm and more) | |
| removal before F18 with F22 checked on the design's own input | 0 / 1 | no dump of that input: it needs an import run with `MITCAD_OFFSET_DUMP` |
| OffsetFaces1 parametric and verified | not run here | also needs mitcad#4956's group F18 with F22; the narrow test asks for it once both are in |

**The corners measured in the import (second round).** Each removal of
an offset's roundings that takes its faces away now traces, with
`MITCAD_IMPORT_TRACE`, what it did at its gap (`gap_measure` in
`geometry/src/draft_rounds.cpp`): `the roundings of F<k> at their gap:
volume taken <v> mm3, the faces beside the gap: <n> vertices, the
largest tolerance <t> mm at (<x>, <y>, <z>), <a> above 0.01 mm (<m> of
them made by the removal)`. The vertices are those of the faces the
faces beside the gap became (grown or trimmed); the count made by the
removal leaves out vertices of the body before it, which may bring such
tolerances of their own. A group of features is traced under its last
one: the foot roundings, F20 with F23 and F24, as F24, the far walls'
group F18 with F22 as F22. `cli.f3d_plate_feet_rounding` runs the import
with the trace, prints every gap's line on a pass too (the bundle's log
is the measure), and asks that the foot roundings' removal makes no
vertex above the geometric tolerance; on a failure of that it adds the
offset's steps carrying the chain. The foot roundings come away before the
far walls' group, so the measure does not wait for port patch 4956
(mitcad#4956), which the far walls' group needs; this branch stands on dev
alone and adds no port patch, so the growth of faces (`BRepLib::ExtendFace`)
is as on dev. The measure reads both walls' volume as one, as the offset
removes both far walls' groups at once (mitcad#4956's lab: 47 mm³ taken,
the same faces at both walls).

## An import without the history: what `--no-verify` turns off (mitcad#5206)

`mitcad-cli import-f3d --no-verify` (`no_verify` of `import_f3d`,
`mitcad_import::Options::verify` off) does not use the history at all
(`replay_design`: `oracle.enabled = false`). So it turns off more than
the checks of the replay against the states:

- the choices of [What the history settles](#what-the-history-settles):
  an extrusion takes its profiles as decoded (the report's note "the
  profiles as decoded"), and a join's bodies, a pattern's guesses and a
  face profile are not tried against the next state;
- the edges of a fillet or chamfer found through the history (by their
  names in a state, their lineage, the history step's proof): only the
  decoded edges looked for in the replay are left, and an item whose
  edges are not there fails with "missing_in_replay … (no history to
  find them)" (`features.rs#dressup_part`);
- a failing item's own state as its fallback: with fallbacks on, the
  file's final bodies stand in from that item on (`Importer::failed`).

The final comparison still runs (that is `--no-compare`). The report says
the history was not used: its `history.not_used`, a last sentence of
`replay_message` (`report::HISTORY_NOT_USED`), and the text's line
`ASM history: N states, not used: …` in place of the states built and the
items matched. `--no-fallback` (`fallback` off) leaves a failing item out
(skipped, its reason in the note) instead of putting the file's bodies in
its place, so with both options the result may differ from the file in
every way the history would have settled. The defaults, and File › Open
and Import, use both.

**"Already made by an earlier item".** Without step-by-step history
(`--no-verify`, or past the history's last state), a fillet or chamfer
whose decoded edges are missing in the replay is skipped as already made
when every point the file keeps of its edges (middle and ends) lies
outside both the replay's bodies and the file's final bodies
(`Importer::already_made`, mitcad#2930). That shows that the material is
gone there in both, not which item removed it. Where the replay's bodies
already differ from the file, as in the reported design below, material
the replay never had passes the same check. With the history the check is
not made: the item's edges are looked for through its state.

**The reported design (MitCad Cloud report #1997).** Imported with
`--no-verify --no-fallback` on 0.89.0, the first extrusion gave a second
body the file does not have and the main body came out 9 mm too deep
(+39.9 % in volume, 281 faces against 729). Five chamfers were skipped
for missing edges, three as already made by the check above, one when its
time was over, and a later join left a sliver body of its own. The
reporter's run is `cli.f3d_reported_no_verify`, which checks that the
report says the history was not used and prints every item's outcome. Its
row (`tools/cli/f3d-designs/b8695c61.txt`) was a `diagnosis:` row, and is
a regression row of the default import since mitcad#5689: its five
fallbacks of the section below that are still open (items 7, 8, 11, 18
and 26) are the row's `fallback:`, every other item is parametric, and
the bundle check fails when one of those goes to fallback or the bodies
leave the file's. Item 16, a chamfer, is a `fallback:` item too: where the
chamfers 7, 8 and 11 come in parametric, it runs on the replay's own body,
whose slits give it six faces more than the file's (230 against 224, all
within 0.01 mm), and its chamfer runs out of time there; on a body built
on the file's stored state it is parametric in half a second. The row's
`face difference: 2` is item 33's: where item 26 comes in parametric, the
join of item 33 leaves its side face apart from the coplanar face beside
it that the file has as one, and the chamfer of item 35 keeps them apart
(731 faces against 729).

**The same design with the default options** (the bundle check of
17.12.2026): the bodies are the file's, the main one 401316.410 mm³
(−0.0001 %) and 102.75 mm deep, the small one hidden. Of the 38 items, 30
are parametric, one is skipped (its sketch was edited after it, and the
history shows no change by it beyond 2.6e-4 mm), and seven fall back, each
with its reason in the report:

- The first deviation is the second extrusion. Its sketch has a circle of
  radius 46 with a line tangent to it at the circle's end, and a line
  across both 0.095 mm above that end. Between the three lies a triangle
  of 3.1e-6 mm², 1e-4 mm wide. The decoded loops chose it among wider
  regions, so the item had two region sets: with the sliver and without it
  (the slivers rule of mitcad#4069). The set with it came within 5.6e-8 of
  the state, but with 18 faces against the file's 17. The plane on which
  the next chamfer names its 30 mm edge ended 0.095 mm short, and the
  circle's cylinder took the rest. The edge was not there, and the chamfer
  fell back. The set without the sliver was never tried, because the
  first set had matched. Now, where an extrusion's decoded set with
  slivers matches its state but not its face counts, it is held while the
  same definition without exactly those slivers is tried. Any other set
  with fewer regions does not count: in a bundle check, taking whichever
  smaller set had the state's face counts replaced right sets whose bodies
  before them already carried other faces, and three designs and a
  pattern's rounding failed. That definition is taken where
  it gives the state's face counts; otherwise the held one is, as before
  (`sliver_free_after` and `face_counts_differ` in core/import-replay,
  mitcad#5206). In bundle checks after mitcad#5500 the second extrusion
  has one region set, the next chamfer comes in parametric and verified,
  and the hold does not act on this design.
- Two chamfers fail in the geometry kernel on the file's own state bodies
  (the item before each one fell back, so the chamfer is built on the
  stored body). On one, the bevels of 13 edges meet each other; on the
  other, the chamfer would take away a face narrower than itself. The
  replay is not the cause there: the kernel's chamfer is. A third chamfer
  fails the same way on its decoded edges. Without one of those edges it
  comes within 10.5 % of the file's volume change, 0.349 mm off, which is
  not taken.
- Three extrusions build results off their states (+34.1 %, −37.6 % and
  97.4 % off in the volume they change).
- The join that left a sliver body without the history comes in
  parametric and verified, as do the chamfer that ran out of its time
  without the history and the chamfer taken as already made.

## A shell's inner faces stored as offsets: the rounded shell of rank 104 (mitcad#5236)

The rank 104 design of the backup corpus (content id `cb878d35`) ends with
Shell2: 2 mm inside, rounded, one plane face removed. Fillet6 before it
falls back (mitcad#5055), so Shell2 runs on exactly the file's own state.
After mitcad#5204 Shell2 was parametric with its inputs read but not
verified. Its state counted as not rebuilt (edge ends up to 0.0166 mm from
their vertices), and the stored wall was 0.30 % more volume than the
replay's (12 089.43 against 12 053.40 mm³).

A read of the stored wall (the live bodies of the history blob, 139 faces)
shows where both come from. 34 inner faces are `off_spl_sur`: offsets of
the body's faces by 2 mm (distance 0.2 cm), each stored with its
approximation and that approximation's fit tolerance. The decoder took the
approximation as the surface. 16 of them have fit tolerances from 0.018 to
0.072 mm. Their supports are sweeps and lofts stored as approximations (8
faces), elliptic cylinders (4) and extrusions of an offset ellipse (`cyl_spl_sur`, 4).
Measured against their supports as MitCad builds them, these
approximations lie 0.009 to 0.060 mm off the exact 2 mm offset, all on
the same side. That is the wall's extra volume. The two edge ends 0.0165
mm off their vertices are on two `par_int_cur` edges: iso-parameter lines
along the two sweep offsets of fit tolerance 0.018 mm, whose
approximations take their face's fit tolerance. No other edge end lies
more than 0.01 mm from its vertex. So the file holds the exact offsets,
and the difference was the decoder's choice of the approximation.

The reader now keeps an offset's definition beside its approximation.
Where the approximation's fit tolerance is larger than the import's
geometric tolerance (0.01 mm, mitcad#224), the converter makes the offset
from its definition: OCCT's offset surface of the support as built, by the
distance's size. It does so only where the approximation shows the offset
(each of nine points across it at the distance from the support, within
twice its fit tolerance and the import's, all on one side). The
`par_int_cur` edges along an offset of a B-spline made so are the offset
along their parameter curve, as a blend's contact curves are on the blend
(mitcad#622). The format notes say more (ASM_FORMAT.md, "`off_spl_sur`
with an approximation too far off"). Faces whose approximation is close
enough keep it, as before. So do faces whose support the converter does
not offset (spheres, tori, surfaces of revolution, approximations in other
parameters).

On the design, all 16 faces pass that check (a read of the stored data
with the converter's rule, before the bundle check). The two gap edges are
now exact, so the state's edge ends lie within 0.01 mm of their vertices.
The rule that gaps up to 0.01 mm only widen the tolerances stays as it
was. Edges along the four `cyl_spl_sur` offsets kept their approximations
(up to 0.072 mm off their face): the extrusion's parameters are not the
file's, and their ends lie within 0.01 mm. The builder gave them the
tolerance they needed, until mitcad#5259 (below) carried the file's
parameters onto the extrusion.

Tests: `offsets_stored_with_an_approximation_too_far_off_are_made_from_their_definition`
(mitcad-asm: B-spline, elliptic cylinder and cylinder supports, either
side, either sense of the approximation's parameters, approximations close
enough or not at the distance), the decoder test of offsets stored with
their approximation, and `cli.f3d_rounded_shell_offsets` on the design
(skipped without it; since mitcad#6053 a part of
`cli.f3d_rounded_shell_wall`, on its import). The design test expects 13 of 15 items parametric,
Shell2 parametric with its inputs read and verified, and the final wall at
its true volume (12 000 to 12 100 mm³). It prints Shell2's outcome,
inputs, change, faces' verdict, note and the final bodies, and on a
failure Shell2's lines of the import trace.

## A stored wall with a face the other way round: the rounded shell of rank 104 (mitcad#5204)

The rank 104 design of the backup corpus (content id `cb878d35`, 15 items)
ends with Shell2: 2 mm inside, rounded, one plane face removed, on the body
that Fillet6 rounds where its contact line folds over. Port patch 5056
builds that wall on the file's own state after Fillet6: valid, the file's
139 faces, 296 edges and 156 vertices, every inner face 2 mm from the body,
12 055.20 mm³, area 12 354.2 mm².

The file's stored wall after Shell2 was built with one of its faces the
other way round from its neighbours: the check found the shell's faces
badly oriented (`BRepCheck_BadOrientationOfSubshape`), and its volume, as
its faces stood, read 15 072.9 mm³ while its area, 12 350.0 mm², is within
3.4e-4 of the replay's. The stored body builder keeps the faces' orientation
as the model gives it, so that the raw volume shows a wrong one, and orients
only whole solids. No earlier healing step changes a face's orientation
(the steps for wires touching at a vertex and edges of more than two faces,
for wires as built and for blends' contact edges on their iso lines). So
the replay's valid wall could not pair with its state: the measures alone
were 25 % apart.

`brep::build_body` now heals such a body once more. When a shell's check in
its solid finds a face oriented against its neighbours, ShapeFix orients
the faces of each shell alike, and the result is taken when it is valid and
keeps every face, shell and solid. ShapeFix splits a shell it cannot orient
whole, and such a result is not taken. The body's note says "healed again
with the faces of each shell oriented alike". The wall is then compared by
its own volume. Its geometry is unchanged: its B-spline inner faces are the
file's approximation of the offset, 1.99 to 2.06 mm from the body, up to
0.06 mm off the replay's wall, and the import's usual rules judge that
difference (the bodies' measures within the history's tolerance, the
change against the file's, and the faces where the volumes do not settle
it). Nothing is accepted beyond those rules.

Fillet6 still falls back (mitcad#5055), so Shell2 runs on exactly the
file's state after it. Tests: `geometry.brep_import_misoriented_face` (a
box whose top is stored facing into it: a third of its volume before, the
box's own after, and a box stored right is not healed again), and
`cli.f3d_rounded_shell_wall` on the design (skipped without it).

On the design, the stored wall then measured as a solid: 12 089.43 mm³ and
12 349.57 mm², against the replay's 12 053.40 mm³ and 12 352.87 mm². Shell2
was parametric with its inputs read, but not verified, for the two reasons
below. Since mitcad#5236 (above) both are gone: the stored wall's inner
faces are the exact offsets, its state counts as rebuilt, and Shell2 is
verified (`cli.f3d_rounded_shell_offsets`). The two reasons, as they were:

- Its state counts as not rebuilt. `StoredFile::lost_faces` finds 8 edge
  ends of the stored wall off their vertices, the largest by 0.0166 mm,
  above `MAX_VERTEX_GAP` (0.01 mm). Otherwise the wall is whole and builds
  valid with all 139 faces. So Shell2 is taken unchecked, and at the end
  the file's body replaces its result.
- Rebuilt, the file's wall would still be 0.30 % more volume than the
  replay's (3 times the history's 1e-3), because its inner faces
  approximate the offset up to 0.06 mm. That is 6 times the geometric
  tolerance (mitcad#224) on main faces, so the rules cannot accept it.

The file holds those faces as exact offsets, which the decoder read only
as their approximating splines (mitcad#5236).

The design test expects 13 of 15 items parametric, Shell2 parametric with
its inputs read, and the final wall at its true volume (12 000 to
12 100 mm³); whether Shell2 is verified is `cli.f3d_rounded_shell_offsets`'
check. It prints Shell2's outcome, its inputs' provenance, its change
against the file's, its faces' verdict, its note and the final body's
deviation, and on a failure Shell2's lines of the import trace. The
design's row in `tools/cli/f3d-designs/` waits for Fillet6 (mitcad#5055).
When the row is added, it expects Shell2 parametric.

## Edges along offsets of extrusions on their exact faces: the rounded shell of rank 104 (mitcad#5259)

After mitcad#5236 the rank 104 design's stored wall (content id
`cb878d35`) has its 16 inner faces stored too far off made as exact
offsets, and the `par_int_cur` edges along its offsets of B-splines lie on
them. The edges along its four offsets of extruded ellipses (`cyl_spl_sur`)
did not. They kept the file's approximating curves, up to 0.072 mm off
their now exact faces, and healing widened their tolerances to that: more
than 7 times the import's geometric tolerance (0.01 mm, mitcad#224). The
first point where the made wall leaves the file was there: an iso-parameter
line is a straight line in the face's parameters, but the file's `(u, v)`
of such an offset are the `cyl_spl_sur`'s, `C(u) + v dir`, and the
extrusion that OCCT builds has its own: the profile's parameter as made
and the distance along the unit direction. The reader therefore gave those
edges the approximation's chart, and the converter took their
approximations.

The converter now carries the file's parameters of an offset onto the
surface it makes, by an affine map of the parameter curve's poles (exact,
for rational curves too):

- of a B-spline, the same parameters (as mitcad#5236);
- of a `cyl_spl_sur`, `(k u, |dir| v)`, `k` the profile's parameter scale
  as made (negative for a reversed profile) and `|dir|` in model units;
- of an elliptic cylinder (a cone record of ratio other than 1 and no half
  angle, made as an extrusion of its ellipse), `(v, s u)`: the cone's `v`
  is the angle on the ellipse, its `u` runs along the axis by `s = |cos|
  u_scale`, negated when its u sense is reversed. The reader keeps the
  cone's chart beside such an offset's definition for that
  (`SplineGeom::Offset::support_chart`), since the cone record itself
  does not keep `u_scale`.

The map holds only where the approximation shows it: at nine points across
the approximation, the offset made at the mapped parameters lies within
twice the approximation's fit tolerance and the import's tolerance of the
approximation at the file's. Where it holds, a `par_int_cur` on such an
offset is the offset along its mapped parameter curve, as on offsets of
B-splines. Where it does not, or for other supports (a cylinder, made in
its own angle; spheres, tori, revolutions), the face stays as it is made
and its curves keep their approximation, as before.

Tests: `iso_lines_of_offsets_of_extrusions_are_on_them` (mitcad-asm: a
`cyl_spl_sur` of an ellipse and an elliptic cylinder with either u sense,
iso-lines both ways on the exact offset within 0.000 001 mm; an
approximation in other parameters and a cone without its chart keep the
curve's approximation), `surface_curves_on_offsets_of_extrusions_are_on_the_offset`
(the decoder: a `par_int_cur` on an offset of an elliptic cylinder is on
the offset, with the cone's chart; on an offset of a sphere, on its
approximation), and `cli.f3d_rounded_shell_offsets` on the design. The
stored bodies' build trace (`MITCAD_IMPORT_TRACE`) now ends with the
largest edge tolerance of the body as healed and of the edges on its
offsets of extrusions ("largest edge tolerance A mm, on N offsets of
extrusions B mm"); the design test reads it from the stored wall's builds
and expects the latter within 0.01 mm. Shell2 stays verified, and the
other expectations of the test are unchanged.

## A pad's gaps after mitcad#4082: a lost profile, lost references, a pattern's inputs (mitcad#4125)

The design `12ba73d9` (a pad of four components, 115 items) came in after
mitcad#4082 with 109 items parametric and six gaps. Four of them were
settled by other tickets on the way: the suppressed Fillet11 (item 104)
comes in with its definition, its edges found on the replay of the
suppressed cut before it (mitcad#4363); the top component's body has the
file's 196 faces (Chamfer1, mitcad#4161); the base has the file's 426
faces and volume (Fillet10's pins, mitcad#4162 and mitcad#4173; the bosses'
tori, mitcad#4174; C-Pattern3's roundings on its copies, mitcad#4274; the
corner bands, mitcad#4363). The face counts on the way are traced
(`trace_face_counts`). What was left:

- **A profile the sketch no longer has (Extrude4, item 59).** The
  extrusion has two profiles; the second is one record of a closed curve
  deleted from the sketch after the extrusion was made (its record names
  no curve of the sketch, `(656, 0)`). The first profile alone selects the
  regions of the file's state. The lost profile read nothing (no region by
  its curves, the regions by curve overlap), so the selection was not
  exact and the inputs were unknown, although the item gave its state. A
  profile no record of which names a curve of the sketch is now left out
  as lost, as a hole whose curves are all gone already was, and the
  selection of the other profiles stays exact (`profiles::mapped_with`);
  where every profile is so, none is left out (mitcad#379 counts them).
  Test: `a_lost_profile_beside_others_is_left_out_exactly`
  (`mitcad-import-replay`).
- **A pattern's inputs (C-Pattern3, item 85).** Its inputs were inferred
  because the definition taken was the one without Fillet4 among its
  objects (the import's own choice). Since mitcad#4274 the definition that
  repeats Fillet4 on the copies, the file's selection with every setting
  read, is the one taken (`read_pattern`), so its inputs are read.
- **References lost in the file (Fillet2, item 46).** The fillet rounds six
  arcs round a boss, three pieces of its inner and three of its outer
  circle. The three outer arcs' names give two faces each that meet in no
  edge of the state before the item ("no edge between the faces named");
  the file's state matches the three inner roundings alone within 3.1e-8.
  The import leaves the three out (`without_stale_edges`), verified
  against the history, with the inputs inferred. The curves two of the
  three inputs store lie on no edge of that state, but the third's lies
  exactly on one (an arc of 34.696 mm): the boss's side face its names
  give was replaced after the fillet was made, and the file's rounding
  leaves that edge out all the same. Neither the names (both faces in the
  state, no edge between them; in other designs the file's reference dumps
  list such an edge as an input) nor the stored curves (one on an edge)
  prove from the file that the three are no inputs, so leaving them out is
  the history's choice and stays inferred. To read them, the decoder
  would have to show that the file's own resolution of such names drops
  the edge (mitcad#5287).

| Group (`12ba73d9`) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 110 / 110 (5 occurrences skipped, nothing to build) | |
| feature inputs read | Extrude4 and C-Pattern3 read; Fillet2 inferred | Fillet2's three lost references (above; mitcad#5287) |
| suppressed items with their definition | 2 / 2 (Extrude16, Fillet11) | |
| final bodies: face counts and volumes | the file's (the design's row: `replay matches: yes`) | |

The design's row (`tools/cli/f3d-designs/12ba73d9.txt`) names Fillet11
parametric and Fillet2 alone inferred; the bundle check's import of it is
the measurement.

## Rank 153: a frame corner's weighted tangent roundings on the design (mitcad#5042)

Fillet1 (item 37 of `920a1cef`; `6418ebb1` is another version that
imports the same) rounds the three edges between a frame corner's tubes
(radius 19.5) with 2 at the tangency weight 2. The file stores the conic
cross-sections of mitcad#4862, and the three blends cut one another past
the rod's tip that they consume. The file adds 104.6 mm³ there. Since
mitcad#4894 that fillet is the rolling ball fillet of the same edges, its
blends cut by one another (port patch 4821) and re-cut with the conics
(`reweight_blends`, [dress-ups.md](../../model-api/src/reference/dress-ups.md#weighted-tangent-roundings-that-meet-one-another)
"Weighted tangent roundings that meet one another"). Before, Fillet1
took the file's bodies.

The narrow test on the stored design, `cli.f3d_frame_corner_roundings`,
asks for the import to reach its end (50 items) and for Fillet1 to be parametric, verified
against the file's state after it, with its inputs read. Its change must
be within the import's change tolerance (1 %) of the file's +104.6 mm³,
and its feature's set must be a constant radius 2 at `tangency_weight` 2.
The items after it must be as they were with Fillet1 taken from the
file's bodies: parametric, with Fillet2 (item 40) skipped. Fillet4
(item 42) belongs to mitcad#5050: its outcome is printed, not checked.
The test runs in the bundle check (the import lab is out of use). If
Fillet1 falls back there, a run of the test with `MITCAD_IMPORT_TRACE=1`
shows the first deviation in `reweight_blends`. The open points that
mitcad#4894 read from the code are where to look:

- a flat face that crosses a blend near the contact lines, read as a
  cross-section;
- the meeting point's Newton steps where two of the three surfaces are
  almost tangent;
- the conic of the first blend taken for the shared edge at a joint of
  one chain.

Items 34 to 42 before and around it (Revolve2, Extrude7, Fillet4) are
checked in mitcad#5050, which extends the same test.

Its first bundle check (bundle-dev-940): the import reached its end and
items 38 to 49 were as expected, but Fillet1 fell back with "fillet
failed; the distances may be too large for the edges". Extrude7 falls
back before it, so Fillet1 runs on the file's stored state 14, which the
narrow-face cleaning of mitcad#4822 rebuilt with one face taken out. That
message is the bevel path's; the rolling ball try that follows it
(`round_and_blend` in `geometry/src/dressup.cpp`) gives its own reason only
in the tries' trace. A failing run of the test with
`MITCAD_IMPORT_TRACE`, `MITCAD_DRESSUP_TRACE` or `MITCAD_DRESSUP_TRIES`
set prints the import's standard error after its failures.

The traced send-back run (same failure, import 531.6 s) shows where
Fillet1 stops. The cleaned stored state 14 has the file's faces but one
(the file's has a plane of 0.017 mm² more; the cleaning took out a band
0.0059 mm wide and 8.7 mm long). On that body Fillet1's four definitions
go as follows:

- definition 1 (its three edges between the tubes, 59.7 mm long, the
  file's set): the bevel path fails. The rolling ball fillet of the three
  edges is built (in 0.97 s), so port patch 4821 takes the corner. The
  re-cut with the conics (`reweight_blends`) then fails after 9 s in
  `common_point`: "fillet blends do not meet where they are cut by one
  another". Newton's steps found no point within 1 µm (`kOnSurfaces`) of
  all the surfaces of a corner or of a cut. The trace does not say which
  corner or cut, or how far off;
- definition 2 (each edge a set of its own): the rolling ball fillet of
  one edge is built, but its blend is cut at a corner of other than three
  faces, which the re-cut refuses;
- definitions 3 and 4 (the edges split, and the three 1 mm edges of the
  triangle at the tip): the edges' fillets are wider than the faces, and
  no ball of radius 2 touches both faces of a 1 mm edge.

So the first deviation is definition 1's re-cut, on the file's own stored
state before the item. The rolling ball fillet builds there, so the cause
is not upstream noise and not the bevel path. Since this ticket that
failure names the corner or cut and the distances (`reference/dress-ups.md`, "Which
error the fillet gives when the re-cut fails too"), and the fillet gives
the re-cut's error, not the bevel path's. The next traced run of the
test shows them. Open: whether a conic surface ends short of where the
three meet (the conic surfaces span only the rolling ball's walk), or the
steps do not converge.

bundle-dev-1011 answered it. The re-cut fails at the cut between the blend
of `E{F37:import(17)|F37:import(18)}` and a face of the rolled body that
has no name (#6), at the first of 32 points along its 3.38 mm. Newton's
steps converge (the last step 0.02 µm) to a point 4.8 mm from the rolling
ball's. That point is 4.95 mm off the new conic surface, whose nearest
point lies at the surface's first v, the start of the walk. So the conic
surface ends short of where that face cuts it. The steps converged on the
tangent plane at the surface's edge, not on the surface.

The fix (`reference/dress-ups.md`, "Past an open end of the walk"): past an open end
of its walk the conic surface goes on as the rolling ball rolls on. The
rolled-on places are exact, not extrapolated. The re-cut also traces each
blend's walk and how far its surface reaches, and each cut's faces and
ends. The test always runs the import with those traces and prints them
on a failure, so the next bundle check shows what face #6 is and whether
the cut now lies on the longer surface.

bundle-dev-1014's trace showed what face #6 is. The longer surface
brought the point inside both surfaces (0.04 mm off each), but the steps
did not converge (the last 1.71 mm long). Face #6 is the piece of the
same rolling ball blend of `E{F37:import(17)|F37:import(18)}` towards the
corner. Its walked surface runs v [-0.2, 11.6], and face #10's walk (the
named face) runs [11.6084, 59.77]. The "cut" between them lies at
v = 11.6084 on #6's surface all along. The kernel built the blend as two
faces and only one carries its name. So the re-cut looked for the cut
between the new conic and the old arc, which meet only on the contact
lines.

The third blend was named `F38:fillet(E{F37:import(10)|F37:import(18)})#0`,
a piece of a split face. The re-cut did not read that name, so that blend
kept its arc.

The fix (`reference/dress-ups.md`, "A rolling ball blend the kernel built as several
faces"): both kinds of piece are re-cut as blends of their edge, and the
edge between two pieces takes the conic across the walk.

bundle-dev-1021's trace showed the pieces taken as blends of their edge
and all three cuts at the corner made: each runs 2.29 mm from where two
contact lines cross to the common point of the three conic surfaces, in
the middle of each blend, on all of them within 1e-12 mm. The re-cut body
then came out invalid. The checker calls a plane and a cylinder
unorientable, and it refused no edge on them. A face is unorientable when
one of its wires fails its checks (crossing itself, not closed, edges in
the wrong order), and the trace did not print wire checks. The re-cut
rebuilds neither face: it replaces only the conic ends on a plane, and on
the cylinders it keeps the contact edges. Those are shared with the
rolled body, and adding their curves on the new surfaces changes them in
place. The weighted fillet's other ways then ran out the item's 60 s, so
the item fell back on time.

The trace now prints, for a face the checker refuses, each wire's failed
check, the edges where it crosses itself, and for each edge what the
re-cut changed on it compared with the rolled body. The next bundle check
shows which edge and what change breaks the plane's and the cylinder's
wires.

The bundle-dev-1021 recheck ran a tip without that trace, so it showed
the same lines. The code explains the two faces. The re-cut leaves the
cylinders' contact edges geometrically as they were (it adds their curves
on the new surfaces and only raises tolerances), and a raised tolerance
cannot make the checker refuse a wire. So the cylinder's fault, and
likely the plane's, is in the rolled body itself: the stored body the
rounding ran on was cleaned of a face narrower than the import
tolerance. The fillet takes a result whose faults lie only in faces it
left as they were (inherited faults, mitcad#5263), and it took the
rolling ball body that way. The re-cut alone checked the whole body and
refused it for them.

The fix: the re-cut takes its body as the rolling ball's result was
taken. Faults only in faces it left as they were in the rolled body are
inherited. A fault in a face it made or rebuilt, in an edge beside one,
or in the shell or solid still refuses it. The trace's last line says
which applied, and the wire trace above it names the faces' faults.

bundle-dev-1028: Fillet1 is parametric and verified (its new faces on
the file's within 0.01 mm, its change as the file's), its inputs read.
The trace showed the two refused faces: a plane and a cylinder of the
stored state, each with an outline crossing itself (edges 2 and 3), every
edge unchanged from the rolled body, two vertices of the cylinder at a
tolerance of 0.458 mm. They were taken as inherited. The next item,
Extrude8 (item 39, a cut), now runs on Fillet1's body instead of the
file's state after Fillet1, and fell back: its eight definitions ran out
of the item's 60 s (77 s in all), where it was parametric on the file's
body. A body that is not marked as checked valid makes every boolean on
it check the whole result, and a result with inherited faults is checked
again for them. The log does not show whether the cuts were refused or
only slow. Changes: a re-cut found valid is now marked so (not this
body, which keeps the stored state's faults). The trace now looks up each
refused face in the rounding's input (refused there too or not, the
widest vertex tolerance there and here). The test runs the import and
the booleans with their traces on and prints a failing later item's
definitions, why each was not taken, and each boolean's phases and time.

bundle-dev-1028 also failed the cleaned stored states' test on item 39.
A later bundle without the branch shows the comparison. There Fillet1 falls
back, and Extrude8's first definition cuts the cleaned state 15 in 0.05 s
and matches its state. On Fillet1's re-cut body all eight definitions ran
out of time. Both bodies lack the narrow plane (0.017 mm²) the cleaning
takes out. The re-cut body differs in what the rolling ball and the
re-cut add: the blend pieces, the conic surfaces and two cylinder
vertices at 0.458 mm. A rounding's result has such vertices tightened
only where it is then valid (mitcad#4463: a tolerance that swallows a
face makes the operations after it fail there), so a body taken with
inherited faults kept them. The re-cut now tightens them on a copy where
no face at a tightened vertex gains a fault. Its trace gives each blend
surface's size and the tolerances before and after. Whether this was the
cause shows in the next bundle check.

bundle-dev-1034 ran the branch without that last change, and Extrude8
fell back again in the frame corner test. The traces show where the time
goes. Each of the cut's booleans on Fillet1's body took 1 to 13 s in the
operation itself, and the attempts of one definition added up to 15 to
81 s. Fillet1's body is not marked as checked (it keeps the stored
state's faults), so each boolean checked the whole result and often made
it again without its face merge. The cleaned stored states' run with the
branch names the surfaces. Two pieces of the blend between the walls
F37:import(10) and F37:import(18) have degrees 6 x 9 with 7 x 147 poles,
and 15 x 15 with 237 x 908 poles. Degree 15 is 5 tripled, so the rational
construction through the conic sections must have failed there. The
fallback construction made the
sections and contact lines polynomial at degree 5 with many knots, and
tripled their degree. The run without the branch keeps the same faulty
bands (0.01148 and 0.03684 mm wide) in state 15. So the stored state's
faults are not what differs, but the size of the blend surfaces is. The
re-cut now gives a surface over degree 9 or 5000 poles as a lighter
B-spline of degree at most 9 with the same parameters, within 1e-6 mm.
On a failure, the frame corner test now prints the import's own lines on
the failing item first, then only its booleans of a second or more.

bundle-dev-1039 ran that change, and Extrude8 fell back again. Its trace
corrects the cause above. Each heavy blend surface is the rational
construction's own, not the polynomial fallback's: three blends came out
at degree 15 x 15 with 237 x 1008, 237 x 908 and 237 x 538 poles, a piece
at 211 x 340. The approximation at degree 9 strayed past 1e-6 mm on every
one, so each was kept, and the cut's booleans still took 1 to 10 s each.
The cause is in the network. An end's conic meets the two contact lines
where they cross its plane, at walk parameters up to 1e-5 apart (A
0.000117357, B 0.000108833 at one end). The sections between were placed
at one walk parameter on both lines, so they met the two rails at
fractions apart by about 1e-7. The surface construction takes a network
only where those agree within 1e-9. Otherwise it reparametrizes each rail
exactly by a piecewise linear law, with a knot of full multiplicity at
every section, and that made the 237 x 1008 poles. The only blend of the
four whose ends meet the lines at one parameter came out at 7 x 147
poles of degree 6 x 9.

The fix: each section lies at k / (n + 1) of both contact lines' ranges.
The rails' rolled-on pieces past an open end are parametrized alike:
rail B's are rail A's scaled by the ratio of the two ranges. They are
joined without rescaling, so each section meets both rails at one
fraction. The lighter-surface step is taken out again, as it never kept
within its fit.

bundle-dev-1045 ran that, and `geometry.fillet_weighted_meeting`'s new
size check failed: the synthetic frame corner's three blends were still
237 x 800 poles of degree 15 x 15. The traced send-back run named the
real cause. The sections are the exact conics (degree 2, rational), but
the rails come at degree 12, the kernel's walked surface's degree along
the walk. With rational sections the surface construction makes a
surface of three times the curves' degrees, and 3 x 12 is past its limit
of 25. So it refused ("the rational curves could not be combined"), and
the next way ran: every curve given as a polynomial curve of degree 5,
the conics with 17 knots and the rails with 45, which gave the 237 x 800
poles. The parameter placement above was not what decided it.

The fix: before that way, the rails over degree 8 alone are given as
polynomial curves within 1e-7 mm (as that way gives them). The degree is
the one from 3 to 8 whose surface has the fewest poles along the walk, and
the conics go in exactly: degree 6 and 7 poles across, like the one light
blend of bundle-dev-1039 (7 x 147, degree 6 x 9). The test now checks
that each blend surface has at most 7 poles across at degree 6 or less,
degree 24 or less along, and 20000 poles in all.

bundle-dev-1045 carried the section placement without that fix, and in
the frame corner test Fillet1 itself fell back. The polynomial way still
ran, and its surfaces came out heavier (237 x 1325 and 237 x 1218 poles
where bundle-dev-1039 had 1008 and 908). The re-cut that built took
35.8 s against 31.3 s, so the item ran past its time (63.5 s) before its
last pass. The rails' lower degree takes that way out of these blends.
In the same bundle `geometry.fillet_tube_node` ran past its 300 s (it
takes 110 to 140 s); its weighted valleys go through the same re-cut,
and their end planes cut the two contact lines at walk parameters far
apart, so sections at one fraction of both lines no longer lie across
the walk. The section placement and the rolled-on rails' parameters are
taken out again: the run showed they were not the cause, and the rails'
lower degree alone takes the conics in exactly.

bundle-dev-1050 failed `geometry.suite.dressup`'s G2 rounding over G2
roundings (a kink of 0.0016 rad at a top rounding's edge to a corner
rounding, at most 0.001 allowed). The G2 roundings build their surfaces
in the same function as the weighted re-cut, so the rails' lower degree
reached them too. There the polynomial way gave them the curvature
continuity their test asks for, and with the conics' exact surface
between the sections it no longer held. The rails' lower degree is now
for the weighted re-cut's blends only, and the G2 roundings make their
surfaces as before.

## Other chain link 24: the pasted body the design keeps elsewhere (mitcad#5104)

Ranks 134 to 136 of the class list (content id `d03dcc34`, one content
in three folders) are another save of [link 21's bearing](#other-chain-link-21-a-text-whose-font-is-not-installed-mitcad5030)
(`11d7acd2`): the same 28 items, the same history state by state. On dev
of 15.12.2026 (the bundle check's trace of `11d7acd2`) both still fall
back on Extrude4 (item 17) and CutPasteBodies1 (item 21).

CutPasteBodies1's state adds two equal bodies (818 faces, 528.352 mm³),
and no body record of the design names either of them: the design keeps
the body pasted under a record of the blob of the component a later item
(Body->Comp3) moved it into. The route for bodies cut from another design
took as the body pasted only a body a record names ("state 36 adds []
kept in the design and [two] not"). Where no body the item adds is named
so, each pair of equal bodies it adds whose solid a body of the stored
design is (a body no body of the state before is) is now a body cut and
the body pasted, the first of the two in the state the body cut (the
history cuts before it pastes; where a record names the body pasted, the
records come in that order too): the body cut leaves the states from the
item's on and the base feature of the body pasted is the item's
translation, as for mitcad#4045. A body the item adds that pairs with
none, or no body of the design that is their solid, leaves the route
untaken.

Extrude4's text takes the substitute font (the file's font is not
installed), and link 21's matching of the file's letters in order found
none ("the file's letters not found in those planes", six outlines in the
sketch's plane and six 0.01 mm below it, as many as the substitute
text's contours). The trace now names which of its conditions fails, with
the places, areas and bounds of the substitute's contours and of the
file's outlines (`the file's letters not matched in order: …`). A probe
import with it showed none of the file's outlines within reach: the
substitute's letters lay inside the text's circle (radius 4 mm), from its
right point counter-clockwise (x from 2.3 to 4.0 mm), the file's outside
it, from its left point clockwise (x from -4.8 to -2.8 mm). The path is a
circle of the profile (no construction circle), and the replay gave the
file's start (`_f3d.pathStart`) only to construction circles, so Mitcad
laid the text from 0 degrees.

A first fix took the circle for one turning clockwise (its normal against
the sketch's) and gave its start to a path circle without a seam of its
own. The bundle check's trace then had the substitute's letters start at
the file's start (180 degrees) but still inside the circle, reading
counter-clockwise: the circle turns counter-clockwise, as the drill
index's of mitcad#1177 does. The two files agree on one rule: the file
runs a whole circle from its start against the circle's turning
(clockwise here), its text on the left of that run (outside). A text above
reads along the run, upright (this file: outside, clockwise from the
start); a text below is that text turned round, hanging from the circle
and reading against the run (the drill index: outside, counter-clockwise,
ending at the start).

Mitcad's circle turns counter-clockwise from the same start, its text
above on its left (inside). The replay now gives a path circle without a
seam of its own the file's start (a circle that makes faces keeps its
seam), and on a whole circle: a text above a counter-clockwise circle is
turned half round on Mitcad's circle (both flips toggled: each character
turned about its place, the order read from the other end) with its ends
swapped (left and right alignment exchanged); a text below it hangs on
Mitcad's right with its ends swapped, as before. On a circle turning
clockwise (`_f3d.pathClockwise`, which the decoder now gives with its
start) a text above is Mitcad's own and one below hangs on Mitcad's right
turned half round; no file seen has one. With the letters in place, link
21's matching takes the file's own letters.

The next bundle check had Extrude4 parametric but its inputs not read
("text profiles select 3 letters of 11 regions, exact=false"): two of the
five letters dip below the baseline into the circle they run along (a
profile circle, not construction geometry), and the sketch's regions cut
each of them in two along the circle. The selection of a text's letters
(mitcad#1177) took only regions bounded by letters' outlines alone, so
those two letters were left out of the cut; the geometric check could not
tell (the cut is 0.01 mm deep, the geometric tolerance), the change was
40 % off. The file's text profiles are the whole letters whatever the
sketch's curves. The selection now also takes a region bounded by a
contour of the texts whose inner point the letters' contours wind round
(a piece of a letter; a region round the letters has them as holes, a
counter winds the other way), and is exact when each region is a letter
or a piece of one, every letter among them, as many letters as the file's
profiles.

The bundle check after it selected all seven regions (the two letters'
pieces, the three letters the circle only touches) as exact, and Extrude4
fell back: every profile loop through the points where the circle crosses
those two letters is refused ("it does not connect to the previous
segment of its loop"), the pieces' own regions and the rest of the
circle alike, both with and without the healing of gaps up to 1e-5 mm.
The crossings are shallow (the letters dip about 0.01 mm into the circle
over a few tenths of a millimetre). The trace now names, for each chosen
region whose loop does not close, its widest step between pieces and its
shortest piece, so that a probe import shows whether the loop has a gap
(and where) or a piece too short for an edge; the design's row is out of
the test until Extrude4 comes in parametric.

Tests: `a_letter_a_sketch_curve_crosses_is_a_profile_in_its_pieces` in
`core/import/src/tests/text_letters_tests.rs` (a circle cutting a
letter's bottom off: both pieces and the other letter are the profiles,
not the rest of the circle);
`a_body_cut_from_another_design_is_pasted_where_the_design_keeps_it_elsewhere`
in `core/import/src/tests/body_tests.rs` (the stored design keeps the
body pasted in another blob: parametric, read, the body cut left out;
without that body the route is not taken);
`a_text_above_a_circle_reads_clockwise_from_its_start` in
`core/import/src/tests/sketch_tests.rs` (the flips, the alignment and the
circle's start, above and below circles turning either way); `a_text_reading_clockwise_from_a_circles_start` in
`core/sketch/src/tests.rs` (the characters outside the circle, clockwise
from its start); `text_path_constraint_records` in
`core/f3d-design/src/tests.rs` (a clockwise circle's start and
`pathClockwise`); the design's row `tools/cli/f3d-designs/d03dcc34.txt`.

## A fin's full round ends otherwise than the file's (mitcad#5353)

A ring with fins (`49ccc315`): the rounding #30 rounds a fin's crest full
from both sides (three edges each side, the radius 0.75 half the fin's
thickness, tangent chains on), and the circular pattern #31 repeats it
with an adjust compute option. By tangency the chains run on over the
crest's top rounding and along the fin's top edges to the ring, a full
round of the fin's top too. Every item before #30 lies 0.0000 mm off its
history state; #30 lies 0.3107 mm (0.75 x (sqrt 2 - 1)) off its own.

For a fillet an adjust pattern repeats, the import offers its tangent
chains one by one before the whole definition (features.rs). The whole
definition tried first instead (bundle-dev-1018) does not help: the
geometry kernel's rounding of all six edges at once is no closed solid,
none of the ways past narrow faces applies, and the chains are taken as
before; the order stays as it was. The chains' body differs from the
file's at the full round's two ends only:

- At the fin's top root, where the full round of the fin's top reaches the
  ring's top and outer cylinder, the file's ball swings about the root's
  corner line on one side: a torus of 1.005 mm², its axis vertical on that
  line, both radii 0.75, its tube's centres 0.75 below the top, through
  135° from the fin's middle into the ring. The kernel ends the full round
  on the ring's outer cylinder with a square corner left.
- At the fin's foot the slope's full round (a cylinder of 0.75 along the
  slope) runs down 0.33 mm² farther in the file; the kernel ends it with
  two spline corners of 0.34 mm².

Neither end is the kernel's rounding with other inputs; building them is
mitcad#5400.

For such a departure the designs test has a row key, `departure fails:
<items>` (with `deviation trace: yes`): an item more than 0.01 mm off its
history state fails the test with the departure lines, and the named
items' bodies (`MITCAD_IMPORT_DUMP_ITEMS`) are kept as
`<id>.failed.dump/` (state and replay before and after, the definition
taken). Test: `f3d-design-rows-test.cmake`.

## Fillet-chamfer ranks 158 and 161: Fillet44 within its item's time (mitcad#5498)

Fillet44 (item 191) took 91.6 s (`de7b8b9d`) and 91.5 s (`a9e82a9a`) in
bundle-dev-1059, against an item time of 60 s; 87.0 and 86.8 s of it went
to evaluating its definitions. The traced import of mitcad#5061 shows
where the time goes, on the import's clock from the item's start:

| from | to | what |
|---|---|---|
| 0.3 s | 20.3 s | definition 1 (the two-edge chain) on a worker, then gives way at its share and goes on there |
| about 21 s | about 41 s | definition 2 (the one edge, which takes in its tangent neighbour) on a worker, gives way likewise |
| 34.5 s | | definition 1 fails in the kernel (34.2 s of recovery builds, none of which builds) |
| about 60 s | | definition 2 is cut at the item's deadline: "the item's time was over" (38.3 s on its worker) |
| 60.5 s | 91.2 s | the retry on the file's state 491 exactly, with half the item's time (30 s): definition 1 again, cut at the retry's deadline after 30.0 s; definition 2 again, cut likewise |

The definitions evaluated ahead do stop at the deadline: their worker's
monitor carries the item's deadline (`ahead::evaluate_on`,
`RecomputeMonitor::within`), the geometry asks it inside OCCT's
algorithms and between the recovery builds (`CancelScope`), and
definition 2 ended with the item's time. Past the item's 60 s only the
retry ran, about 30 s of evaluation.

That retry kept the rounded body (F105.b0, which matched state 491) and
brought in only bodies 0.024 mm off their state that the rounding does not
touch (a ring body and its 31 pattern copies). It evaluated the same two
definitions on the same body, each with less time than before, and could
give nothing else. Such a retry is no longer made (`retry.rs`,
`unbuilt_dressups`): where every definition of the item is a fillet or
chamfer naming its body, none of them built a result, and the retry keeps
every body they act on. The builds tried and what they build are as
before; only the repeat goes. Item 191 then ends at its deadline, about
60 s and its checks. A retry that brings a rounded body in is made as
before.

The tangent chain still makes definition 2 the same build as definition
1, and it runs until the deadline after definition 1 failed (about 25 s);
cutting it would change which definitions are tried, which this change
leaves as it was.

`cli.f3d_floor_loop_roundings` and its `.a9e82a9a` version check that the
report has no exact retry for item 191 and that it took at most 75 s
(unchecked under `MITCAD_TEST_TIME_SCALE`).

## Which way the plate's chain is offset (mitcad#5411)

The reported plate `98a29231`'s OffsetFaces1 moves the pockets' faces
and the faces joined smoothly to them, its roundings taken away first and
made again on the moved faces (carry_tangent). Once the roundings are
taken away (that needs the face removal's fix of mitcad#4956), the far
walls' upper strips and chamfers are in the offset's input, but not in
its result, so the far walls' roundings (F18, F22) are not made again.

In the OCCT lab, on the offset's exact input (`MITCAD_OFFSET_DUMP`), the
kernel's offset of the body with MitCad's own parameters (tolerance 1e-6,
partial intersection, sharp joins; the pockets' 30 faces running along z,
-0.1 each) gives no solid: a compound of 7 shells. The main shell (283
faces) is left open at a foot corner of the plate far from the pockets
(x 0 to 64, y 14 to 248: the conical foot there, its B-spline corner
patches with edge tolerances up to 0.0044 mm, and the faces round them),
and that foot's cone, a cylinder and the underside's plane come out as
untrimmed faces of their own. The other three feet of the same kind come
out right. The kernel rebuilds every face of the body, also those that
do not move. With complete intersection the result is not valid either.
On such a compound of shells `checkshape` reports nothing; the volume
says otherwise (-8.4e17 mm³). The kernel's history of that result gives
each far wall's strip and chamfer one image (the strip 95.5 mm², down to
z 14.63; the chamfer 380.3 mm²), so the kernel's naming loses nothing.

MitCad's offset of faces (`offset_chosen`) therefore fails its first way
("the offset produced no solid": the kernel's offset ran once) and moves
the chain through the regions the faces enclose (`move_through_region`).
That way's result has no face named after either far wall's strip or
chamfer, and the four side walls next to them come out in two pieces
each. Every face of that result is named, so the four faces are not left
unnamed but are gone from it, or carry other names. Which of its regions
takes them (a region at the new place cut or joined by a signature it
shares with another, or the names of the cells' faces) is not yet known:
the regions route traces its surfaces, each region with its sides and how
many result faces carry each surface's name (`MITCAD_SHELL_TRACE`, the
result with `MITCAD_SHELL_DUMP`), and the kernel's offset traces how many
solids and shells it gave (`MITCAD_IMPORT_TRACE`). One traced import of
the design, with the face removal's fix in, settles it. The regions route
also traces each name of the body that no face of its result carries:
whether it was a moved face, a wall's (with the names and areas of the
result's faces on that wall's surface, so a renamed face can be told from
a removed one) or a face away from the moved ones. The plate feet test
(`cli.f3d_plate_feet_rounding.<id>`) runs the import with the shell and
draft traces on and prints those lines on a failure.

**The cause, from the bundle check's trace.** The regions route describes
each region by the side of every surface it lies on, the surfaces
continued without end. Two kinds of cells got a hollow's sides without
being one:

- Beside each far wall's foot rounding (F23, convex, between the chamfer
  and the step's underside at z 4), the corner the rounding took away (a
  hollow, 18 mm³) lies outside the rounding's cylinder and on the material
  side of the chamfer and of the step's underside. So does the material
  far behind the wall, the cylinder between the two. At the new place that
  material (a cell of 3457 mm³ between x 93.9 and 102.9) had the corner's
  sides and was cut away, the chamfer and the strip with it: no face of the
  result lay on the chamfer's surface.
- Beside each pocket's vertical corner rounding (F21, F24, concave), the
  corner the rounding fills (material) lies on the same sides as the open
  pocket. At the new place it was cut as pocket, so the corner came out
  sharp and none of the 14 moved roundings had a face in the result.

A hollow's or a part's sides that a cell in neither (the body's material
away from the moved faces, or space outside it) also has now mark a cell
at the new place as that region only where it overlaps it (by volume,
taken back by the motion for a moved face); otherwise the cell is left as
it is, traced as "a region at the new place left".

**After that fix.** The plate feet tests passed in bundles dev-1161 to
dev-1163 with OffsetFaces1 still falling back for the same reason ("the
moved faces no longer meet the faces a rounding joined", the row the test
prints on a pass), so a rounding is still not made again after the
regions route. Those tests passed, so no trace of the route after the fix
was kept. The narrow tests now require OffsetFaces1 parametric and
verified; their next failure prints the regions route's trace after the
fix. Each cell at the new place whose sides a cell away from the moved
faces shares is traced with the share of its volume found in the region
it would be. Each rounding whose sides no longer meet is traced with
where each side lies on the moved body: on how many faces, and the faces
next to them. That tells a side gone from the body from two sides that no
longer touch.

**The pocket corners' slivers.** That trace (bundle dev-1166) showed the
overlap fix working at the far walls: each wall's upper strip (95.5 mm²,
down to z 14.63) and chamfer (380.3 mm²) are in the regions route's
result, as in the kernel's own offset in the OCCT lab. Three of the
pockets' narrow flat corner faces (F19, 45-degree faces 0.17 mm wide
between a side wall and a rounding of 3 that runs smoothly from it) were
not. At the new place the flat face, offset, meets the side wall 0.1 mm
further out, and between it and the rounding's cylinder continued past
their smooth edge lies a sliver of pocket (0.007 mm³) on the same sides
as the corner's material beyond the rounding and as the open pocket. The
sliver lies wholly where the faces moved through, so it overlaps nothing
old; it was left as material. The flat face was lost with it, and the
rounding ran on past its smooth edge to the side wall (a face carried past
the edge where it runs smoothly into the next, which the check of
mitcad#5838 refuses). A cell at the new place
with shared sides that overlaps neither the region it would be nor a cell
away from the moved faces of the same sides is now what the old cell of
its sides nearest to it (middle to middle) is: the old sliver, about
0.1 mm away, rather than the corner's material, about 1 mm away. The trace
says for each such cell how it was told.

**The roundings' sides on pieces of pieces.** In bundle dev-1170 the three
slivers were cut as pocket (each told by the old sliver 0.10 mm away,
against 1.36 mm to the corner's material), each flat corner face is in
the result (2.77 mm²) and every name of the body is carried. With the
regions route's result accepted (bundle dev-1181), making the roundings
again stopped at its second layer: no edge between the recess's ceiling
(`F17:end(...)`) and the moved recess wall beside it, the ceiling on no
face. Taking the roundings away splits the ceiling (`F17:end(...)#0`,
`#1`), and the regions route splits those pieces again where it builds
the moved faces (`#0#0`, `#0#1`, `#1#1`). A name refers to every piece of
its face, pieces of pieces too (`Shape::find_faces`), but the roundings
made again took off only the last piece mark, so `#0#0` counted as `#0`,
not as the ceiling. They now take off every piece mark.

**One radius for a feature's roundings.** With that, bundles dev-1210 and
dev-1214 made the first three layers again (2, 9 and 12 roundings) and
stopped at the fourth, the radius-2 roundings of F23 between the recess
ceilings and the pockets' walls and corner roundings. It is the only
layer whose roundings measured different radii: 2.000000 on most faces,
1.999991 and 2.000001 on faces of approximated surfaces. Each edge was
given its own measured radius, and the kernel makes a run of tangent
edges with radii that differ as a rounding whose radius changes along the
run. A feature's roundings whose measured radii lie within the radius
spread (0.1 %) of each other are now all made at their median, the
feature's one radius; the trace names each rounding so changed with its
measured radius. (An earlier guess, that the booleans left a ceiling in
two pieces on one plane, was wrong: dev-1214's trace showed no such
pieces, the two faces on that plane being the two recesses' ceilings,
and the join tried for it is taken out.) Where a layer's roundings still
cannot be made, the narrow test now prints the kernel's faulty runs of
edges (with their roundings and the kernel's status) and corners;
dev-1214 had that line, but the test did not print it.

**The foot rounding's whole run.** Bundle dev-1218, with one radius, still
stopped at the fourth layer, and the line now printed named the cause: no
faulty run, but four faulty corners, at (98.53, 44.9, 4), (98.53, 81.1,
4), (157.47, 44.9, 4) and (157.47, 81.1, 4). F23 rounds each pocket's
foot all round: along the moved side walls, round the corner roundings
F22 made before it, and along the end chamfer, which does not move. Only
the roundings beside the moved faces were taken away, so F23's run along
the chamfer stayed, grown over the corners. F22's corners were made
again ending on it, a state the history never had, and F23's roundings
made again along the side walls ended there, at the edge of F22's end on
the kept piece (x = 98.53 is the kept piece's edge on the ceiling, y =
44.9 the corner rounding's edge, 2 mm from the moved wall). Now a rounding
taken away takes with it the rest of its feature's run, the faces of the
same feature it runs on into smoothly, away from the chain. The run is
made again in one piece after F22, at its radius, as the history made
it.

**The fourth layer made but not valid.** Bundle dev-1222 took F23's whole
run away (each face of it traced) and the kernel made the fourth layer,
its corners too, but the geometry checker refused its result
(`a rounding made again along the moved faces' edge would cross itself`).
The words are those of a feature standing at the moved edge (mitcad#3080);
which face the checker refused, and why, was not traced. The layer's
failure now traces each face the checker refuses: what the layer made it
from (a rounding between two named faces, a corner at a point, or a face
of the body before the layer), its kind of surface, its bounds, the
checker's words for it and its outlines, edges and vertices, and where an
outline crosses itself; the test prints that line.

**Where the fourth layer is refused.** Bundle dev-1232 printed it, the
same in both designs: of the layer's 2 runs (one round each pocket's
foot), the checker refuses 2 faces, both at one corner, the left pocket's
inner end towards y = 83. The end wall (x = 118.1 after the offset, the
pocket's end and the recess's end in one plane) has an outline crossing
itself at (118.1, 82.0414, 2.0), and the face of F20 (the 2 mm rounding
between the recess ceiling and that wall, x 116.1..118.1, y 82.04..86,
z 2..4) has an outline not closed; both are also not orientable. The
point is where F23's run ends on the wall: along the edge between F20 and
the pocket's corner chamfer F19, which reaches the wall exactly on the
line where F20 touches it (z = 2; the chamfer's line on the wall at
y = 82.0414 is the exact offset of 82.0 by 0.1 mm). The run's end on a
face its rounding touches tangentially gives the kernel a degenerate end.
The runs' other ends, the right pocket's mirrored corner among them, are
not refused. The history's stored faces of F23 at that corner are pieces
(each touching only one of the two faces its name gives), so the history
alone does not show how its run ended there. The trace now names the faces beyond the two crossing
edges, where their curves on the wall meet and how far from their shared
vertex (dev-1232 gave only that vertex), and the open ends of F20's
outline; with `MITCAD_OFFSET_DUMP` set, a failing layer's body and edges
are written for a run in DRAW. Next: whether the crossing lies within the
import's geometric tolerance of the vertex (then a matter of the vertex's
tolerance), or the end is built wrong (then the layer alone in DRAW).

**The run's end at that corner is built wrong.** Bundle dev-1239 printed
the details, the same in both designs. The end wall's crossing outline has
two edges whose curves on the wall overlap: one beside the face the kernel
made at the run's end (a corner at (118.1, 82.0414, 2.0)), the other on no
face but the wall's own, a free edge. F20's outline is open between
(118.1, 82.0414, 2.0), on the wall, whose vertex the kernel left with a
tolerance of 0.798 mm, and (116.1, 83.081, 4.0), on the line where F20
touches the ceiling, beside no other face: F20 has no edge along the run's
rounding there. The kernel built the rounding's end, but did not join it
to F20 and the wall; it is not a matter of the 0.01 mm tolerance. The
history names the corner's faces of F23 as at its point-symmetric twin in
the right pocket (c51 and c52, near y = 44): only a rounding between the
ceiling and F21 is given there, and pieces with a rail of length 0 beside
F20, and the kernel takes the run on along smooth edges over F20 to the
wall. The twin's end, and the mirrored corner (c52 and c53, where the
history gives the roundings along F20 and F19 themselves), pass, the
geometry being mirrored to the micrometre; so the end's failure lies in how
the kernel builds this one end, which only the layer run alone shows. The
layer's trace now also gives each run of edges (its number of edges, how
many the layer gave, its ends, and the edges the kernel took on), and the
plate feet test writes a failing layer's body and edges into the build
tree (`plate-feet-layers/<id>/layer-1-body.brep`, `-edges.brep`,
`MITCAD_LAYER_DUMP`) for that run in DRAW.

Bundle dev-1245 printed the runs and wrote the layer, the same body in both
designs (byte for byte), 14 edges at radius 2. The right pocket's run has
11 edges, 8 of them given, from (137.9, 43.9586, 2) to (137.9, 82.0414, 2),
both ends on its end wall where F20 touches it; the kernel took on F19|F20,
F20|F21 and F17:end|F22. The left pocket's run has 11 edges, 6 given, from
(118.1, 45.0299, 2) (beside the pocket's other corner, where the corner
rounding F24 stands in place of a flat corner face) to (118.1, 82.0414, 2),
the refused end; the kernel took on F20|F24, F20|F21 twice, F17:end|F22 and
F19|F20. So the refused end is taken on along F19|F20 as is the right run's
first end, which passes. Running the written layer alone in DRAW (`restore`
the body and the edges, `explode` the edges, `blend` at radius 2 on all
14, `checkshape`) is the next step; if the kernel's end is at fault there,
the fix is a port patch.

Until then the plate feet test says what is true today (bundle dev-1268):
OffsetFaces1 parametric and verified, or falling back only where its
roundings are made again (a rounding whose sides no longer meet, or a
layer the checker refuses); any other fallback, a refused removal among
them, fails it. On that fallback it prints the layers made, the refused
layer's faces and runs and the files written, so each bundle's log shows
how far the roundings came.

The fault lies a layer before the refused one. Bundle dev-1278 wrote the
refused layer's input again; read as text, it already has the left pocket's
run ends at (118.1, 82.0414, 2) and (118.1, 45.0299, 2) with vertex
tolerances of 0.80 and 3.39 mm, where the right pocket's are 0.0001 mm. The
left end belongs to the edge where F20 ends against the offset's narrow
strip at the pocket's corner (the strip tangent to the corner's vertical
rounding of 3.1, meeting the end wall at 45°): an ellipse arc that should
run from where the corner's rounding cuts it (parameter 2.751) to the wall
(π), but the kernel stopped it at 2.946, the middle of that span, with its
curve on F20 built over the same half span, 0.39 mm short of the wall, and
widened the vertex to reach it. The mirrored corner's arc ends on its
vertex (5.893 to 2π). The geometry of the two corners is mirrored to the
micrometre, and the face lies beyond F22's reach, so the layer of F20
(layer 1) made the edge. That layer is valid to the checker; the next one
cannot close F20's outline there. Each layer is now checked for edges that
end farther than 0.01 mm from their vertices: such a layer is traced (the
edge's faces, its curve's parameters, the gap and the vertex) and its input
written like a refused layer's, so the next bundle writes the input the
kernel's step can be made again from in DRAW and, with it, a port patch.

Where in the kernel (bundle dev-1283, read from the source; not yet run):
the edge is made by `ChFi3d_ComputeCurves`
(`ChFi3d_Builder_0.cxx`), whose cylinder-and-plane case intersects the
two surfaces exactly (an ellipse) and trims it at the parameters of its
two end points. Each end point is the middle of the end's point on either
surface (`pfin = (S1(Parfin) + S2(Parfin)) / 2`), and the distance between
those two points becomes the curve's tolerance. Both measurements fit one
fault there: the end's point on the strip is the run's start point
(117.949, 82.192, 2.761) instead of the wall's (118.1, 82.041, 2). The
middle of that chord lies, on an ellipse, exactly at the middle parameter
(2.946 of 2.751 and π), and the chord, 0.79 mm, is the vertex's 0.798 mm.
So the caller that ends F20's run against the strip passes the strip's
end parameters of the wrong end on one of two mirrored corners (the two
pockets' F20 cylinders have their axes the opposite ways, along +y on the
left and -y on the right). That caller is the port patch's place; the lab
finds it with the F20 layer's input (`restore` it and the edges, `blend`
the layer's 9 roundings at their radii, as the trace lists them, `explode`
the result's edges, and print the end points the cylinder-and-plane case
gets). The plate feet tests run in every check now (the ctest label
`every-check`): bundle dev-1283's second check skipped them, as they had
passed with the same sources in its first, and a later bundle wrote over
the input that first check had written.

Run in the OCCT lab (after bundle dev-1291, port patch 5411): the F20
layer's input written by dev-1291's check, its ten edges rounded at 2 mm
with the plain build and with the ride on contact lines, gives the same
three wide vertices of the left pocket's run as the import (0.80 mm at
(118.1, 82.04, 2), 3.39 mm at (118.1, 45.03, 2) and 0.49 mm at
(116.51, 42.99, 3.96)). The cut on the strip is made by
`ChFi3d_Builder::PerformIntersectionAtEnd` (from `PerformOneCorner`), and
the wrong end point is the rounding's, not the strip's: the cut runs over
the faces at the end from the contact on the top to the contact on the
wall (the end wall is F20's own face on that side, so the last face, the
strip, is OnSame there). On the last face the end on the rounding,
`pfil2`, is the rounding's crossing with the edge between that face and
the wall; that edge (the strip's vertical edge, from z = 2.26 up) ends
above the contact at z = 2, so no crossing is found, and `pfil2` stays the
previous face's crossing, the strip's far edge. The update of the contact
with the wall (`IntersUpdateOnSame`) then moves the wall's end to the
contact, but, unlike the first side, which reads its end on the rounding
from the updated contact, the second side kept the stale one (OCCT 8.0.1
does the same). The patch reads it from the updated contact where the edge
was not crossed. With it the arc runs from 2.751 to π, ends on the wall's
point, and the layer has no vertex above 0.01 mm (the three above gone;
its volume change 178.2454 to 178.0629 mm³). Of the lab's other cases, a
slot's floor rounding at a round post now adds its exact material (0.04516
of 0.045168 mm³, 0.00196 without the patch) and a lid's end rounding's
largest edge tolerance falls from 1.67 to 0.002 mm.

Bundle dev-1306, with patch 5411: layers 0 to 3 are made again (4 of the
9 layers, F23's among them), and the fifth, F24's one rounding between
the wall and a pocket's end, finds no edge
between them. The two faces meet along two edges: F20 rounded one of them
(`E{…}#1`), F24 the other after F23 had rounded the pocket's corners. A
rounding's sides are read from its name, which gives the two faces but
not which of their edges, so F20's rounding made again (layer 1) took
both edges, and none was left for F24. Since then `round_layer` leaves
an edge between a rounding's sides to a rounding of a later layer between
the same faces when that rounding's face in the input body lies nearer
along the edge (the mean distance from five points inside the edge), so
that each edge is made again by the feature that made it and in its
order. Each edge left so is traced (`left to a rounding of a later
layer`).

Bundle dev-1308: layer 1 left that edge to F24 as above, and layers 1 to
3 were made, but F24 still found no edge after layer 3. Its wall side had
lost no named neighbour, so the edge went into a face without a name. The
pocket floor's rounding by F23 runs along a corner rounding that goes on
smoothly into the floor's edge with the wall, and the kernel's rounding
carries a run of edges on along the edges tangent to it (every edge of
the run's spine is in its history: `Contour` and `Generated` give it).
F23's run rounded F24's edge at 2 mm, unnamed. `round_layer` now looks
after each layer for edges of later layers' roundings in its runs. Such
an edge, at the later rounding's radius, is named after that rounding,
and the rounding is not made again in its own layer, unless an edge of it
is left outside every run. At another radius the run is not the rounding
asked for, and the layer is refused and traced. A rounding that finds no
edge now also counts the faces without a name beside its sides and writes
its layer's body.

Bundle dev-1312: F23's run took F24's edge as above (traced, F24 made with
layer 1's run of F20 and F23 at 2 mm), and layers 0 to 6 were made (F66
and F67 included). The two edges layer 6 left to a later layer lie in the
other pocket: the pockets' long walls are coplanar, and the regions route
names each piece after both. The eighth layer (F68, 11 roundings of 0.5)
was refused by the kernel at two corners, (137.9, 82.04, 17) and
(137.9, 43.96, 17): the ends of the right pocket's wall rim that F68
rounds alone, where F67's rim rounding of the same radius runs on round
the pocket from the bevels. In the layer's input (its body written by the
run) F67's rounding ends at each bevel on a small plane in its section,
r² − πr²/4 = 0.0537 mm² (a quarter circle of 0.5 cut from a square of
0.5, at right angles to the bevel), as in the replay of the file
(mitcad#4600), and F68's contact with the wall at 16.5 mm meets that
plane's lowest vertex, on the bevel's edge. In the replay the fillet
feature makes F68 after F67, leaving those planes as 0.0222 mm² facets.
`round_layer` built each layer only at the kernel's defaults, while the
fillet feature builds again where the kernel cannot (`round_edges`,
mitcad#4481): with the walk finer for a twisted contour, at OCCT's
tolerances tightened for a corner that found no curve of an edge on a
face round its vertex. A layer is now built again by the same rule (the
same edges and radii on the same body, the result checked as before), and
each refused corner traces the kernel's word on it, so that a corner
refused for another reason shows which.

Bundle dev-1315: the same eighth layer, refused at the same two corners
with the kernel's word "IntersectionAtEnd : the max number of faces
reached" (so the second builds above do not apply). In DRAW on the layer's
input, F68's rim edge alone fails so too. At each corner the rim's vertex
has three edges: the rim, the wall's edge with the small plane and the
top's edge with it. F68's contact with the wall ends at that plane's
lowest vertex (the plane is as high as the radius, 0.5); its contact with
the top runs on past the plane, beside F67's rounding, over the top to the
plate's far edge, and the kernel's walk round the vertex along the top's
outline to that point passed its 15 faces. The kernel already ends a
rounding past a ledge narrower than its reach by cutting it with the
ledge's plane and capping the part past the ledge, but only where the
cut crosses the next face's edge partway and that face is a plane. Here
the crossing is the cut's own start and the next face is F67's rounding,
tangent to the top. Port patch 5411 now covers that end too: the whole
cut lies past the ledge, the small plane goes, and the cap in its plane
takes the whole of F67's edge with it along that edge's own curve. In
DRAW the layer is then valid (356 faces to 367), each corner capped by a
0.02222 mm² face, the facet the file's own state leaves there.

Bundle dev-1323: with that patch the eighth layer (F68) is made, and the
ninth (F70, the rim roundings of the left pocket, 0.5) found no edge for
its rounding between the pocket's wall and the plate's edge rounding F34
(a torus of 10 tangent to the plate's top along a circle). The pocket's
corner lies over F34, where it falls below the top by up to 0.2 mm, so in
the replay before F70 the pocket's walls and the corner's rounding run
down onto F34, and F70's rim rounding runs from the top onto F34 there
(its faces named after both edges, one with rails of 3.91 mm on F34 and
none on the wall). On the layer's input the walls end at the top's plane
on a sliver of it (the plane facing into the pocket, bounded by the
pocket's corner and F34's circle, about 4.7 mm²) with a lens of material
below it down to F34. The same sliver is in the body the kernel's offset
was given (before the offset, the walls at their old place), so the
removal of F70 made it: the top, grown over the gap, went on over the
pocket's corner, and the gap was closed there with the lens. A removal
of roundings is now checked for each rounding's two sides meeting again
in the body without them, as the rounding is made again along that edge;
a body where they do not is refused at that reach, with the rounding,
where it lay and the faces next to its sides, and with the plate feet
test's folder set its input and result are written
(`removal-<n>-input.brep`, `removal-<n>-result.brep`) for DRAW
(`removefeatures`). The next bundle check shows whether a reach takes F70
away to the state before it, or the removal of such a rim rounding needs
the kernel's removal of features patched.

Bundle dev-1325 (`24523ade`): the check refused the removal at the reach
of 1.5, and the kernel's own reach then gave a body that passed it but
added 2173.8 mm³ instead of about 8 (the pocket filled), on which the
eighth layer (F68) was refused as not valid. The input and result the
check wrote show the cause in the kernel's removal of features: the
grown top (over the pocket's corner), the grown F34 (under it) and the
pocket's walls (grown down to F34) close a thin lens off in the pocket's
mouth, a solid of grown faces alone whose top looks into the pocket,
against the top it grew from. The kernel then joins solids across the
grown pieces they share, and the lens became material. Port patch 5411's
removal part
(`5411-bopalgo-removefeatures-space-closed-off-behind-a-grown-face-not-joined.patch`)
leaves out, before that join, a solid of grown faces alone with a face on
the outside that looks the other way than the face it grew from; the
solids that fill the gap lie on the material side of each grown face.
With it the removal at 1.5 is expected to give the walls down to F34 and
the state before F70; the lab case `5411-plate-rim-lens` (the dumped
removal) and the next bundle check are to show it.

Bundle dev-1330 (`24523ade` and `98a29231`, the same layer inputs): with
that patch the removal at 1.5 took F70 away. It took 7.723 mm³ in one
region, every vertex beside the gap within 0.01 mm, and the rounding's
sides meet again. The chain's offset and the layers up to the seventh
(F67) were made. The eighth (F68) was made, but the cap at each end of the
wall's rim rounding (in the small plane F67's rounding ends on, as
above) failed the kernel's check as badly oriented. In this layer's
input that small plane and F67's rounding beyond it lie reversed in the
shell (the same shape, F67's cylinder with an indirect frame). In an
earlier check's input, which the lab case `5411-plate-rim-end-on-cap`
holds, they lay forward. The kernel's ledge cap gave the face beyond the ledge (here
F67's rounding) to its data turned forward. The cap's sides are oriented
on it by that face's orientation in the data, so a face reversed in the
shell gave a reversed wire. Port patch 5411 now keeps the face's own
orientation. Its lab case `5411-plate-rim-cap-flipped` holds this layer's
input; the lab and the next bundle check are to show it.

Bundle dev-1335 (`24523ade`): with the cap's face kept in its orientation
every layer was made again (the fifth, F24's one rounding, inside the
second's run), every removal as before (F70 7.723 mm³, F68 11.577 in two
regions differing by 0.011, F66 7.801, F24 82.469 in two regions differing
by 1.259, F22 44.397 in two equal ones, no vertex beside a gap above
0.01 mm). The result came within the tolerance of the file's state after
the item. However, the volume the item takes is -316.57 mm³ against the
file's -226.00 (28.3 % off): the replay takes about 90.6 mm³ more than the
file. So the item fell back. That run printed only the two volumes, not
where the result and the file's state differ, so the cause is not yet
known. The narrow test now traces that difference for OffsetFaces1 (the faces only in the
replay and only in the file's state, with their areas and boxes) and
writes the bodies the item was checked with, and accepts this fallback,
with every layer made, until the cause is found.

**Where the extra volume lies (bundle dev-1337's bodies and trace).** The
analytic surfaces of the replay's result and of the file's state after the
item, compared one by one, and the test's "differs" lines name the faces.
The file moves the upper pocket's walls F13:side(c55), (c57) and (c58)
(and the right pocket's c51 to c53) by 0.1, its narrow 45° faces (F19)
and its 3 mm corners (F21, grown to 3.1). It rolls every 2 mm corner of
F24 and F22 again at 2 mm between a moved wall and one that stays: the
corner at (116, 40) goes to (116.1, 40) at r 2. The pocket's far wall
F13:side(c56) at x 103 (c54 at x 153) stays, and so do the recess's walls
below F17:side(c100) to (c109) at x 94 and 162, y 38 and 88. The replay
moved those walls too: x 102.9, 153.1, 93.9, 162.1, y 37.9, 88.1. It grew
the recess's eight corners of F24 to 2.1 about their old axes instead of
rolling them again. The walls' areas times 0.1 make up the 90.6 mm³. The
offset's chain (10 chosen, 34 in it) grew from the moved walls through
those corners (they run along z) round the whole recess and to the far
wall. The roundings of F22 among them were taken away and made again
(mitcad#4843's rule: a rounding of the chain made by a feature that also
made roundings beside it), but the far wall they had led to stayed in the
chain. The corners of F24 were not taken away at all: that rule spared
every rounding of a feature one of whose faces was chosen.

**The fix.** The rule spares only a chosen rounding's own run (the
feature's roundings of the chain joined smoothly to the chosen one through
one another). The chain is then grown again from the chosen faces without
the roundings taken away. A face it no longer reaches stays where it is,
and the rounding is made again between the moved face and it. A rounding
taken away so that meets no moved face is left in place (the recess's own
corners between two walls that stay). Traced as "reached only over
roundings taken away, left where it is" and "beside none of the moved
faces, left where it is" (`rounds_taken_away`,
`geometry/src/draft_rounds.cpp`).

Bundle dev-1351 (`24523ade`, its second check): with that OffsetFaces1
comes in parametric and verified (F65 and F72). The narrow test
`cli.f3d_plate_feet_rounding.24523ade` accepted a fallback of the item
until then; it now asks for the item parametric and verified like the
others (mitcad#7740), and on a failure prints its row, the layers made,
the regions' trace and the faces where its result and the file's state
differ. `98a29231` had no test in that check (it was taken out on
27.12.2026 as a repeat). It is registered again with the same
requirement, and when it fails its test imports `24523ade` too and names
the first row and the first traced step where the two differ. Once it has
passed it may be taken out again, with the check named here.

| Group (`98a29231`) | Achieved / target | Cause of the gap |
|---|---|---|
| the way that builds the offset of the chain known | 1 / 1 (the regions the faces enclose; the kernel's offset of the body gives no solid) | |
| kernel's offset of the body on the plate | 0 / 1 (7 shells, open at a foot corner far from the pockets) | the kernel rebuilds the faces that do not move; at that foot corner's B-spline patches it leaves them open |
| far walls' strips and chamfers named after the regions route | 4 / 4 (bundles dev-1166, dev-1170; 0 / 4 before the overlap fix) | |
| pockets' narrow flat corner faces (F19) after the regions route | 3 / 3 in bundle dev-1170 (0 / 3 in dev-1166) | |
| body's names carried by the regions route's result | all (bundles dev-1170, dev-1181) | |
| roundings' layers made again after the chain's offset | 9 / 9 in bundle dev-1335 (`24523ade`; the result within the tolerance, its volume 28.3 % off the file's change, above); 7 / 9 in bundle dev-1330: the eighth (F68) made with its two caps badly oriented, the face beyond each cap reversed in the shell (above); 8 / 9 in bundle dev-1323 (port patch 5411): the ninth (F70) found no edge between a pocket wall and F34, the removal of F70 having grown the top over the pocket's corner (above); 7 / 9 in bundles dev-1312 and dev-1315 (F24's with F20's): the eighth (F68) refused by the kernel at the two corners where it meets the planes F67's rounding ends on (above; port patch 5411 now caps those ends, valid in DRAW, the bundle check to show the rest); 4 / 9 in bundles dev-1306 and dev-1308 (port patch 5411); 3 / 9 in bundles dev-1210, dev-1214, dev-1218, dev-1222, dev-1232, dev-1239 and dev-1245 (0 / 9 in dev-1181) | dev-1306: the fifth layer (F24) found no edge, the one it rounds taken by F20's rounding made again between the same faces (above); | the fourth layer (F23): in dev-1218 its four corners not made beside its run left in place; since dev-1222, with the whole run taken away, made but refused by the checker at one end of the left pocket's run, on the end wall where F20 touches it (dev-1232): the kernel's end there not joined to F20 and the wall, a vertex of 0.798 mm (dev-1239) |
| OffsetFaces1 parametric and verified | 1 / 1 on `24523ade` (bundle dev-1351); `98a29231` not yet seen with the chain grown again; before, 0 / 1 (bundles dev-1181, dev-1210, dev-1214, dev-1218, dev-1222, dev-1232, dev-1239, dev-1245, dev-1306, dev-1308, dev-1312, dev-1315, dev-1323, dev-1325, dev-1330, dev-1335, dev-1337) | `98a29231`: its test was out of the checks when the chain's fix came (registered again, mitcad#7740). Before: the roundings above; since dev-1335 the volume the item took, 90.6 mm³ more than the file's, as the chain grew past corner roundings into the far walls and the recess's walls, which the file leaves in place (fixed, above) |

## Other chain link 24 follow-up: the text cut's letter pieces (mitcad#5497)

The rank 134 design's text cut (Extrude4, #17, 0.01 mm deep along a
circle, the file's own letters) fell back after mitcad#5104: every
profile loop through the points where the circle crosses the two letters
that dip into it was refused ("it does not connect to the previous
segment of its loop"), and the healing of gaps up to 1e-5 mm did not take
them either. A trace of the loops' pieces in the bundle check showed the
letters' pieces off the circle's arcs' ends by 0.01 to 0.13 mm, and the
pieces of one letter edge not meeting each other: no tolerance matter.
The file's own letters are laid out with each of the file's edges one
curve (`text::join_runs`, mitcad#3875): a cubic B-spline of the edge's
Bézier pieces, seven control points or more. A text's profile curve
(`TextOutline::region_curves`) takes each piece as one line or Bézier
curve on [0, 1]: it read such an edge's control points as one curve of
a higher degree, which lies off the letter, so the circle was cut where
it crosses that curve and the letter where those parameters fall on its
real pieces (and on the first of its spans only).

Since mitcad#5497 the profile curve takes such an edge as its Bézier
pieces again, and the edge stays one edge (`RegionCurve::edges`): whole,
it is one curve of its pieces, as before; cut by another curve, the part
within the cut is one piece of that curve (`RegionCurve::geometry`), as
the file's edge is one. A piece of a text contour shorter than the
resolution at a cut goes into the piece beside it.

Tests: `core/sketch/src/text_dip_regions_5497_tests.rs` (a letter whose
V bottom dips 0.01 mm into a circle, as lines with a joint 40 nm on
either side of the crossing, and as one edge of two Bézier pieces); the
rows of `d03dcc34` and of `11d7acd2` (another save of the same design)
are back in `f3d.corpus_designs`.

## Hairline slits a profile leaves out: the reported design of report #1997 with the history (mitcad#5500)

With the default options, the reported design of MitCad Cloud report #1997
(row `b8695c61`) comes in with the file's bodies. In the bundle check of
18.12.2026, 31 of its 38 items were parametric. Extrude2 (item 5) was the
first item off its history state. Extrude8 (6) was skipped, and Chamfer9
(7), Chamfer15 (8), Chamfer2 (11), Extrude17 (18) and Extrude19 (26) came
in as base features.

**Extrude2: two slits its profile leaves out.** Its sketch has an arc of
radius 49 mm and a circle of radius 49.00018 mm about one centre, and two
lines 9e-5 mm apart. Between them lie two slivers: a half ring of
0.028 mm² and a strip of 0.003 mm². The file's profile leaves both out.
So the state keeps two slits, 1.8e-4 and 9e-5 mm wide and 72 mm deep. The
decoded loops no longer close: the sketch was edited after the item. The
regions came from the probe of the next state, which counted both slivers
as filled (a point inside a region 1e-4 mm wide tells nothing of its
material). With them the result came 2.2 mm³ over the state's change of
287300.96 mm³, with 35 faces and 26511 mm² less area than the state's 42
faces and 89539 mm². The slits' walls account for that area:
(154.1 + 154.1 + 30.0 + 29.9) mm × 72 mm ≈ 26500 mm². The set without the
slivers was never tried, and every other set was further off. The
as-decoded definition then gave +34.1 %.

A probed set now comes as found, then without its slivers, as a decoded
set does (mitcad#4069, `RegionSet::variants`). A sliver is a region
narrower than the import's tolerance, measured as twice its area over its
boundary's length, among wider regions (`slivers_among`). The history
tells which set is right: without the two slivers the prism holds
3990.289 mm² × 72 mm = 287300.8 mm³ against the state's 287300.96 mm³. A
third sliver of the set, a wedge up to 9.4e-4 mm wide, lies beside one
chosen region only. Leaving it out moves a wall by less than 0.001 mm and
does not open a slit. Test: `a_strip_narrower_than_the_tolerance_is_a_sliver_among_wider_regions`
(`features.rs`).

**Extrude8: the cut of the two slivers.** Its state takes away 0.775 mm³.
That is 0.031 mm² (the two slivers together) over 25 mm. The faces show
the same thing: state 4 has a floor of 0.031 mm² at the slits' foot and
the outer cylinder in two faces, and state 5 has one cylinder from 15 to
112 mm and no floor (42 faces against 41). The import tried each region
alone and found no set. Its profile also selects a face of Extrude2's
result (1050.18 mm²). That face could not be projected into the sketch,
because Extrude2 comes after the sketch. The profile area the change asks
for, less that face, is below zero, so no area search ran. The item is
skipped because its change lies within 2.6e-4 mm.

**Chamfer9 does not run on its own state.** With Extrude8 skipped,
Chamfer9 ran on state 4's faces, which still have the floor and the
divided faces, not on state 5's. Its 13 edges run along the face at the
slits' foot. On those faces the bevels meet each other. The retry on the
file's state 5 did not run: the bodies agree within the tolerance, so
nothing was replaced. Whether Chamfer9 builds on the exact state 5 body
is therefore not shown by this run. The claim of mitcad#5206 that it
fails there is not borne out by it.

**The others.**
- Chamfer15 (8) runs on Chamfer9's stored state 6, face for face (54
  faces each). There one edge's chamfer is wider than the face it would
  take away. Without that edge, the result is 10.5 % off (0.349 mm).
- Chamfer2 (11) runs on stored state 7 plus Extrude3, which is verified
  (68 faces each). Here too a chamfer is wider than its face.
- Extrude17 (18) has its profile read exactly (7 of 9 regions). It still
  changes 1038.18 mm³ against 1664.53 mm³: 626.35 mm³ short, which is
  2.64 mm across the profiles' 237.18 mm². Its second side's distance is
  not read from the stream (`extents_read [true, false]`). The brackets'
  inner faces lie 9.2e-5 mm from the walls of the strip slit.
- Extrude19 (26) cuts 18.57 mm³ against 23.85 mm³ (0.1 mm off).

These stay as their notes say. The row says `deviation trace: yes`, so
the next bundle check prints the first item more than 0.01 mm off its
state, with the faces only it or only the state has.

## A text embossed on a cone: its profile read (mitcad#5404)

A reported ring embosses a text onto the conical face of its flange from a
sketch on a plane tangent to that face. Emboss takes such a sketch since
mitcad#5404's first round, but the item still fell back: the emboss's only
profile source is the text's (a text profile source, no loop list of sketch
curves), and the decoder read an emboss's profiles from loop lists only. The
emboss named no sketch, so the replay took the last sketch before it and
guessed its regions: the region of 799 mm² that holds the text sank
-72.17 mm³ against the file's -50.31 mm³, and the other regions changed
-100 mm³ or reached past the cone's apex.

The decoder now gives the emboss's sketch from its text profile source too,
and the texts it names (`_f3d_text_profiles`, as for an extrusion of a
text's letters, mitcad#1177) with `whole`: an emboss selects a text as one
profile, every letter of it, where an extrusion selects one profile per
letter. The replay takes the letters' regions and the pieces of letters
that the sketch's curves cross (here the projected ellipse through the
text, mitcad#5104); the set is exact, and the emboss's inputs read, when
the emboss selects only texts, every letter bounds a chosen region and
each region is (a piece of) one letter. Test:
`an_embossed_text_s_letters_are_its_profiles` (`core/import`) and the
design's row (`3a5d0119`).

## Tracing a text cut's open profile loops (mitcad#5030)

The small ball bearing's text cut (#17 of `11d7acd2` and its other save
`d03dcc34`) fell back after mitcad#5104: every profile loop through the
points where the path circle crosses the two letters that dip into it
was refused ("it does not connect to the previous segment of its loop").
mitcad#5497 found and fixed the cause (the letters' edges read as one
curve of a higher degree, see its section above). Both rows are in the
test again. The traces written to find such a loop stay, under the
import trace (`MITCAD_IMPORT_TRACE`):

- The import traces each chosen text region's loops: the widest step
  between consecutive pieces, the kinds of the pieces on either side of
  it, the shortest piece, and whether the loop closes. A loop that
  closes gets a line too, so a quiet trace is not mistaken for one cut
  off.
- When the geometry kernel refuses a profile loop, it traces the refused
  segment: its kind, how far apart its ends are, how far each end lies
  from the nearest end of the segments before it, and where the segment
  before it ends. When the healing of gaps fails too, it traces why
  (`geometry: profile ...` lines, at most twelve of each kind per run;
  `geometry/src/profile.cpp`). The error itself stays as it was.

## A profile's faces the sketch cannot take: the report #1997 design's Extrude8 (mitcad#5561)

Follow-up of the section above. The trace of the first bundle check
holding mitcad#5500's change (bundle-dev-1065-r) was not kept, so whether
Extrude2 now comes in parametric is still to be read from a traced import
of row `b8695c61`.

**Extrude8: the area search for the sketch's regions alone.** Its profile
selects two slivers of its sketch and a face of Extrude2's result
(1050.18 mm²). The face cannot be projected into the sketch, because
Extrude2 already uses the sketch (`faces_into_sketch`), so the replay's
profile holds only the sketch's regions. The profile area the change
asks for was still taken less the face: 0.775 mm³ / 25 mm − 1050.18 mm²
is below zero, so no area search ran, and each region alone gave no set.
The face is now projected first, and where it stays out of the profile
and its prism cannot hold the change, the area search looks for the
change in the sketch's regions alone: 0.031 mm², the two slivers
together (`regions_target_area`). Where the faces are taken, or they
leave part of the change, the area is less the faces as before. Test:
`the_regions_alone_make_a_change_the_faces_left_out_cannot_hold`
(`features.rs`). The item's inputs are not `read` then (a face of its
profile is not in the replay's), so it comes in with its profile
inferred.

**Extrude17: its extent is read.** The trace's `extents_read [true,
false]` lists the candidate extents, not the two sides: the first
candidate, the decoded one, is read, and the second is a guess. Its
626.35 mm³ shortfall therefore does not come from a side's distance;
its cause is still to be found at its first deviation.

The chamfers Chamfer15 and Chamfer2, Chamfer9 on state 5's faces and
Extrude19 need the traced import with the bodies dumped
(`MITCAD_IMPORT_DUMP` with `MITCAD_IMPORT_DUMP_ITEMS`) before a port
test or a fix; the row stays diagnosed until then.

## A text along an open arc: the side its characters stand on (mitcad#5404)

With its letters read, the ring's emboss sank -25.86 mm³ against the
file's -50.31 mm³ (bundle-dev-1073). The first deviation is in the text's
sketch, not in the emboss. The emboss definitions of single letter pieces
show it: the pieces between the text's arc and the projected outer edge of
the cone sank their full 0.4 mm, those past that edge, over the round
beyond it, 10 to 41 % of it. The text runs along an arc about the cone's
apex and hung from it by its capitals' top, one text height too far out
on the cone. Its letters are 127.8 mm² (the regions inside them, coloured
across the letters' outlines). The file's change of 50.31 mm³ is these
letters all sunk 0.4 mm. The material the file removes is centred at
[-0.06, -30.76, 12.91], and the letters wrapped one text height (5.98 mm
along the cone) further in are centred at [0.08, -30.83, 12.92]. The
design's preview shows the text whole on the cone, upright from outside.

The file's text path record stores each character's placement: its
baseline direction, its up, and its pen moved up to the font's ascender
line. The ring's characters' up points to the arc's centre, and their
pens lie 7.46 to 7.58 mm in from the arc, Arial's ascender at the text's
6 mm capitals being 7.58 mm: the text stands on the arc with its
baseline, on the side of the arc's centre, which is MitCad's text above
its path. The decoder took `isAbovePath` from the order of the
placements, which the drill index of mitcad#1177 showed for a whole
circle. The ring's characters are stored against their reading
direction, as a text below its path is there, because on an open arc the
order follows the arc's own direction. On an arc that is not a whole
circle the decoder now decides by where the characters stand: the mean
distance of their pens from the arc along their up, above where it is
more than half the text's height (the ascender, about 1.26 capitals'
heights, for a standing text; the ascender less the capitals' height,
about a quarter, for a hanging one). Whole circles keep the order.

Test: `a_text_along_an_open_arc_says_which_way_its_characters_face`
(`core/f3d-design`); the design's row (`3a5d0119`) shows whether #10 now
matches its history state.

## Both far walls' groups measured apart (mitcad#5607)

The offset of faces carrying its chain removes both far walls' groups
(F18 with F22 and their corner patches) of the plate feet design in one
removal, so the gap's trace of mitcad#5018 gave one volume for both
walls (42.970 mm³ on `98a29231` and `24523ade` in bundle-dev-1039 and
-1078). The trace now also gives the volume taken in each region of the
removed faces (`gap_regions_measure` in `geometry/src/draft_rounds.cpp`):
`volume taken <v> mm3 in <k> regions: <v1> mm3 over <a1> mm2 of faces
about (<x>, <y>, <z>) and …, the regions' volumes differing by <d> mm3,
within (or beyond) the geometric tolerance's <t> mm3 over their faces`,
before the vertices beside the gap.

- A region is the removed faces that share an edge or whose boxes come
  within the group's largest radius of each other: the faces of one far
  wall (the two walls are about 50 mm apart, at x 103 and x 153).
- Each solid of the body before less the result is taken in the region
  whose box is nearest it, each solid of the result less the body
  before added there (counted negative).
- Two regions take the same volume within the geometric tolerance when
  their volumes differ by at most 0.01 mm times the larger of their
  removed faces' areas: the volume those faces displaced by the
  tolerance would change.

`cli.f3d_plate_feet_rounding.98a29231` and `.24523ade` require the far
walls' line (`the roundings of F22 at their gap`) with two regions
within the tolerance, and no vertex beside the gap above 0.01 mm, beside
the foot roundings' requirement (F24). With port patch 4956 alone, on
an earlier replay's body, the walls took 26 and 22 mm³ (mitcad#4843).

## The report #1997 design in a bundle check's trace (mitcad#5600)

Follow-up of the section above. No single import was run. The bundle
check keeps a passing run's whole trace beside the row's work files
(`<build>/tools/cli/f3d-designs/b8695c61.trace`, until its next run), and
bundle-dev-1078's was read. That bundle holds mitcad#5500 but not yet
mitcad#5561's area search of the sketch's regions alone.

**Extrude2 and Extrude8 come in.** Both are parametric and verified,
their changes the file's (`change_difference` 0), their profiles
inferred. Every one of the 26 items traced lies within 0.01 mm of its
history state: Extrude2 and Extrude8 within 0.0009 mm (volumes
413387.093 against 413387.352 mm³ and 413386.351 against 413386.577).

**Chamfer9: the first item off, on faces that are not the state's.** The
replay's body before it is state 5's within 8.6e-4 mm but has 46 faces
against the file's 41:

- Extrude2's profile has a line and an arc that meet at a grazing angle.
  The 0.0009 mm by which they lie off the file's faces moves their
  corner 0.12 mm along the line: the replay's corner is at (-35.619,
  -18.916), the file's at (-35.725, -18.855). So the chamfer's edges
  there are 7.021 and 8.319 mm long against the file's 6.899 and 8.441
  mm, and are not found by the file's.
- The two hairline slits leave their walls as faces of their own, on
  the planes beside them but 0.000133 and 0.000674 rad off them. The
  edges across the slits' mouths are shorter than 0.001 mm, in the
  replay and in the file.
- Six small faces of 4e-9 to 0.031 mm² that the file's state does not
  have stay in the replay. The 0.031 mm² is the area of Extrude8's two
  slivers.

On that body the kernel fails the chamfer: the bevel along a straight
edge of 30 mm and the arc after it crosses the bevel of another edge. The retry on the exact state keeps the replay's body, which
matches the state within the tolerance (mitcad#285), and evaluates
nothing again (mitcad#5498). So the chamfer was never run on the stored
state 5 body. Whether it builds there is still to be shown; the stored
state 5 has the slits' mouths too.

**Chamfer15 and Chamfer2 fail on the stored bodies.** Chamfer9 fell back,
so Chamfer15 runs on the stored state 6 body itself (54 faces against
54). The kernel's bevel along its chain of eight edges fails, and the
tries past the narrow faces build nothing (`ChFi3d_Builder: only 2
faces` with walls). The chain runs over Chamfer9's bevels of the slits' walls: faces
0.000477 rad and 0.00366 mm apart, and 9.41e-5 rad and 0.00172 mm apart.
Chamfer2 runs on the stored state 7 body with Extrude10's parametric
extrusion on it (68 faces against 68). The kernel's bevel along its
three edges fails. With the tangent chain, the file's chamfer takes ten
edges, among them one of no length across a slit's mouth (concave). The
definition of those ten edges is the same chain and is not run twice.
Both are kernel failures on the file's exact faces. A port test needs
the inputs, which the probe now writes.

**Extrude17.** The profile is exact (7 of 9 regions). The file's join
adds 1664.53 mm³ and the replay's 1038.18 mm³. Among the file's new
faces is a cap of 88.865 mm² that the replay does not make. It lies up
to 7.040 mm off the replay's body. Its area is that of the profile's
three regions at sketch x −50 together (38.086 + 42.557 + 8.223 mm²),
and the shortfall, 626.35 mm³, is that area over 7.05 mm. The material
the file adds is centred 25.3 mm along x and 17.6 mm along z from the
replay's. So the replay builds those three regions short of the file's cap.
Their extent at that end is what to read next, against the dumped
state 12 and 13 bodies. The join also has a face 9.24e-5 mm off a
face of the state, the strip slit's wall.

**Extrude19.** A text cut 0.1 mm deep. The letters were looked for 0,
−0.1 and 0.1 mm off the sketch's plane: 27 outlines in the first two
planes, none in the third, and the font's letters matched none of them.
So the font's own letters were cut. They remove 18.57 mm³ where the
file's remove 23.85 mm³, and the 0.1 mm off is the cut's depth where the
file's letters reach past the font's. The cause to find is why the
file's 27 outlines (21 letters and their holes) do not pair with the
font's.

**The probe.** The row's `probe:` imports the design once more in the
bundle check (a probe's switch value may now list items, mitcad#5600).
With `MITCAD_IMPORT_DRESSUPS` it writes the failing chamfers' inputs with
the stored bodies before and after them (`b8695c61.dressups`). With
`MITCAD_IMPORT_DUMP` and the five items it writes their bodies and states
(`b8695c61.items`). `MITCAD_IMPORT_TRACE_MISS` puts each result's first
deviation in numbers into the trace. The folders are in the check's
`build/tools/cli`. From them come the port tests of Chamfer15 and
Chamfer2, Chamfer9 on the stored state 5 body, and the first deviations
of Extrude17 and Extrude19.

## The report #1997 design's five items on the file's own state bodies (mitcad#5621)

Follow-up of the section above. The probe's dumps of bundle-dev-1082 were
run in the OCCT lab (DRAW, the port's chain), each item on the file's own
stored state body before it.

**Extrude17: the kernel's join drops a block.** The extrusion's extents
are the file's: 7 mm and 1.5 mm back (its parameters' expressions in the
file). Its seven regions make four rectangles: 46.309, 51, 51 and
88.865 mm². Prisms of those four, joined to the stored state 12 body,
give the file's state 13. The exact join (no fuzzy value, or 1e-5 mm)
gives back the body without the 88.865 mm² block, warning of edges too
small: 401059 mm³, the replay's 401058.832. With a fuzzy value of 1e-4 mm
the join gives 401685 mm³, the file's. The block's side lies 1.8e-4 mm
off a wall of the body and 7e-7 mm off the edge where a step 0.00018 mm
wide below that wall meets the bore's chamfer. Those are faces the file's
own body has.

So the shortfall of 626.35 mm³ is that block, its cap the 88.865 mm²
missing at the far end. A join within the import's tolerance now checks
that its result holds every solid of its tool. A point inside the tool
solid that lies outside every target must lie inside the result (the
solid's centre of mass, where that is inside it). Where one does not, the
join is retried with the smallest fuzzy value that holds them all
(`drops_tool`, geometry/src/boolean.cpp). A synthetic body with the same
step and wall was joined right by the exact union, so the design's row
is the test: Extrude17 (#18) is expected parametric.

**Chamfer9, Chamfer15 and Chamfer2: OCCT fails on the stored bodies too.**
Chamfer9's 13 edges, placed on the stored state 5 body (41 faces), fail
there as on the replay's 46 faces. So the replay's extra faces and the
moved corner are not the cause. Each body has two wall faces 0.0002 and
0.00014 mm wide (0.0146 and 0.0102 mm², the hairline slits' mouths,
72 mm deep). They continue a neighbouring wall at 1.3e-4 and 6.7e-4 rad.
Run one edge at a time:

- Chamfer9: the tangent chain from the 0.0002 mm edge to the 0.00014 mm
  edge fails (a 6.9 mm line, an 8.4 mm arc of radius 8, a 5.46 mm line).
  The R44.5 arcs and the lines beside it build.
- Chamfer15 (on state 6): the five edges on the slivers' side fail, and
  the three mirrored ones build.
- Chamfer2 (on state 7 with Extrude3): the edge whose end bevel reaches
  the 0.00014 mm wall fails, and the other two build.

The OCCT lab case `5621-sliver-chamfers` runs them; the port patch is
mitcad#5627.

**Extrude19: the font is the file's, the place is not.** The text is
"Wild_Images  HF-1 + 220g" in bold Arial (weight 700), 6 mm capitals,
along a path. The installed bold Arial's letters at that size have the
areas of the file's 21 letter pieces within 0.03 mm² each (W 24.969, H
16.947, the i's stem and dot 6.223 mm²): 23.83 mm³ at 0.1 mm, against
the file's 23.85. The file's letters stand outward on a baseline of
radius 50.0 mm. The replay's text regions are split by c29, the bottom
face's inner edge of radius 46. So the replay's letters reach into the
bore, and 22 % of their area cuts nothing. The file's letters moved
toward the centre by about 4.9 mm give the replay's 18.57 mm³ (4.5 mm:
20.53, 5.0 mm: 18.22). That is also why `file_letters` pairs none of the
file's 27 outlines: each lies about 4.9 mm from the font's contour, far
beyond 2 % of the height. Where the layout on its path departs from the
file's characters' placements is mitcad#5628.

## A text that faces away from its open arc (mitcad#5628)

Follow-up of the section "The report #1997 design in a bundle check's
trace" above: the report #1997 design's Extrude19 (#26).

**The text's definition.** Sketch11's text (`t46` in the replay's region
names, `t0` in the decode) is "Wild_Images  HF-1 + 220g", bold Arial
(weight 700), 6 mm capitals, centred, along a path. Its path is the
construction arc `c3` of the decode: 50 mm about the sketch origin,
counter-clockwise from the sketch x axis to the opposite side (0 to π).
It is not a whole circle, so it has no `_f3d.pathStart` or
`pathClockwise`. `isAbovePath` is true: the characters' pens, on the
font's ascender line, lie 7.60 to 7.72 mm from the arc along their up, so
the text stands on the arc with its baseline (mitcad#5404). Its vertical
alignment is 3 (middle). A text along a path does not use it: the
file's letters stand with their baseline on the arc.

**The first deviation: the side and the turn.** The text path record's
placements give each character's up. All 24 point away from the arc's
centre, within 4° of the direction from the centre to their pens (the
first: up (−0.816, 0.579), its pen 57.72 mm from the centre in the
direction (−0.853, 0.521)). The pens run from 148.6° to 36.3° about the
centre, in the order of the text. So the file's text stands outside the
arc and reads clockwise, against the arc. MitCad
lays a text above its path on the path's left, and its arcs turn
counter-clockwise, so the left is the centre's side. The replay's text
stood inside the arc with its up toward the centre: its letters lay
between 44 and 50 mm from the centre instead of between 50 and 56. The
face's inner edge at 46 mm (`c29`) then crossed them, and part of each
letter lay over the bore. The offset from the path was right: the
baseline is on the arc in both. mitcad#5404's ring has its characters'
up toward its arc's centre, which is why the side and the turn showed
only here.

**The fix.** For an arc that is not a whole circle the decoder writes
`_f3d.pathUpOutward: true` when most characters' up points away from the
arc's centre (`up_outward`). Such a text reads against MitCad's
counter-clockwise arc. The replay lays it as MitCad's text turned half
round on the arc (both flips: outside when it stands on the arc, inside
when it hangs from it). Its ends are swapped as well, so that a
left-aligned text starts from the arc's end, where it begins reading. A
centred text, as here, stays centred. Whole circles keep their own rule
(mitcad#5104), and texts whose characters face the arc's centre are laid
as before. The path is read as an arc only when its record is one (class
`F0130424`). The arc reader takes any record's numbers, and the labels
along construction lines of mitcad#5379 were otherwise read as arcs: their
cuts fell back in the first bundle check of this change.

Tests: `a_text_along_an_open_arc_says_which_way_its_characters_face`
(`core/f3d-design`) and `a_text_facing_out_from_an_open_arc_stands_outside_it`
(`core/import`). The design's row (`b8695c61`) shows whether Extrude19 now
comes in parametric with the installed font's letters.

## A fin's full round built in one rounding with its ends (mitcad#5400)

The ring with fins of the mitcad#5353 section above (`49ccc315`), its
rounding #30. On the file's own state before #30 (the dumped bodies, in
the OCCT lab) the kernel's rounding of all six edges failed at the foot
only: each side's end there went to the corner of the faces round the
vertex, two spline corners that do not meet at the fin's middle. The top
root ends were cut flat by the ring's cylinder.

Port patch 5400 makes both ends in the rounding itself (no corner of
another kind, no fallback):

- At the foot the ring is flattened across the fin's footprint by the
  fin's root plane, and the slope meets that plane on the cylinder's bottom
  edge: the flat shows below the slope as a sliver. Each side's end there
  ends on the root line and on the slope's edge with the sliver; the
  sliver's plane cuts the full round and the sliver grows up to the cut,
  0.4125 mm² as the file's.
- At the top root the later side's ball turns about its root line into
  the ring, a horn torus (both radii 0.75) cut by the cylinder, 1.0051 mm²
  as the file's; the earlier side's end stays cut by the cylinder, as the
  file has it. The two sides' contacts on the top are one edge.

The six edges rounded at once, the x +0.75 side's chain first as the
definition gives them, make a valid solid of the state's volume, 0 mm³
apart from the file's state after #30 both ways (the side by side runs of
one chain on the state stay as they were).

The import now takes the whole definition first for a fillet an adjust
pattern repeats when two of its tangent chains round one face full from
both its sides (two chains whose edges border two or more faces in
common: `chains_round_a_face_full` in
`core/import-replay/src/features.rs`, test
`chains_rounding_a_fins_top_from_both_sides_round_it_full`): built one
after the other, the second chain's ball no longer meets the first's at
the full round's ends. Independent chains keep the chains first. The
design's row reads #30's departure from its deviation trace (no
`departure fails:` line in a bundle, mitcad#5410). Port test
`geometry.port.5400` (a synthetic ring and fin of the same shape).

A review after the merge read #30 as still built one chain at a time,
0.3107 mm off its state, with no sign of the whole definition in the
trace. Those traces were of two later bundles cut from dev before the
merge, so they had neither the port patch nor the new order. The trace
now names the order of a dressup's whole definition and its tangent
chains, and why (`import: edges by their names: the whole definition
first, its tangent chains one at a time after it (two chains round one
face full from both its sides)`; `dressup_chain_order` in
`core/import-replay/src/features.rs`), so a trace shows whether the
whole rounding was offered before what it then took.

## The first far wall's group: its foot rounding starts at its seam (mitcad#4956)

The removal of the group F18 with F22 at the first far wall of `98a29231`
(and `24523ade`), item 69 (OffsetFaces1), was taken apart in the OCCT lab
on mitcad#4843's dump of the replay's body before it (307 faces), with
the gap filling's pieces written out. Each wall's group was removed alone
and the two walls compared, the second mirrored onto the first.

**The first deviation: the foot rounding's seam.** The rounding of 2
between each chamfer and the floor is one of the faces the removal grows
to close the gap. Both walls' roundings have the same range on their
cylinders, 1.31 rad, but the second wall's starts at -1e-16 and the
first's at exactly 0: its seam lies on its edge with the chamfer. Grown
all the way round (a reach of 15 mm, MitCad's first, and the kernel's
own), `BRepLib::ExtendFace` made it the whole cylinder with the
surface's own seam, so the first wall's rounding kept its seam on that
edge. The body checked as valid but had 154 and 134 mm³ added instead of
about 22 taken, with edges of 2.3 to 2.9 mm along the chamfer's foot.
The rounding did not need to be grown round at all: it runs on
tangentially into the chamfer and the floor, and the gap lies along its
length, at its ends. Port patch 4956 no longer grows a face round its
periodic direction where both its sides across it run on tangentially
into faces that stay, as port patch 5018 already did for a side that is
not periodic. Now the faces next to the gap are trimmed to the same
pieces at both walls, and the first wall's body has 26 mm³ taken.

A first version of the patch turned the closed face's seam off its edge
instead, as the kernel already did for a face running across its seam.
That fixed the plate too, but every rounding grown round (a rounding's
range starts at 0) got the turned seam. The bundle check had
`geometry.port.3818` at 180 s instead of 21 and a reported nut's rounding
over its limit of 10 s. In the OCCT lab, on that test's wedge, the
strips' removal ran past 900 s with the turned seams, instead of 84 s
(refused) stock. With the growth bounded instead, the same removal is
done in 3 s, valid.

The rule holds only where the removed faces meet the rounding at its ends
across that direction. Applied to every such rounding, it made
OffsetFaces1's first removal fail: the pockets' rim roundings of 0.5 at the
plate's underside (F70) cross the rounding of 3 between the underside and
a boss's conical foot at a slant, and that rounding, a torus running on
tangentially into both faces across its minor circle, was not grown round.
The gap's faces then missed it and the removal deleted it, which the offset
refuses (one face beside the roundings lost), so OffsetFaces1 fell back
before the foot roundings' removal (bundle-dev-1053). Grown round as
before, it is kept: in the OCCT lab, on the removal's exact input, valid,
8 mm³ added, as without the patch.

The side wall ending tangent on the rounding of 3 at the far corner (the
ticket's lead) is not where it goes wrong. Its extension is trimmed there
by its own edge, as at the second wall.

**The growth below the seam left out.** `ExtendFace` also grows a
periodic face only down to its surface's period start, so a face that
starts at 0 is not grown on that side unless it is grown all the way
round. A first version of the patch grew it below 0 too (a synthetic bar
whose rounded step starts at its seam: its end removed with a reach of
2.5, stock refused). The lab took the two changes apart on the dump: the
growth alone gives 154 mm³ added, as stock. The growth changes how
far many faces near a seam are grown, and the bundle check that had it
timed out in `geometry.fillet_web_pocket_cusps` (a web link whose large
boss has its seam on a top strip's foot; its fillets' strip removal uses
the same growth). The patch keeps the stock growth.

**What was left: the input's foot corner vertices.** The body before the
removal had a vertex of 2.88 mm tolerance at the first wall's foot corner
(side wall, floor and foot patch), and of 2.44 mm at the second wall's,
bridging a foot patch edge that ended about 2 mm short of the side wall.
The rebuilding of the solid joined the floor's tangent line with the foot
rounding to that vertex (an edge of 1.24 mm, a groove of about 0.1 mm²:
the 4 mm³ more taken). They came from the removal of the roundings before
this group (F20 with F23 and F24); port patch 5018 (mitcad#5018, above)
no longer grows the foot patches under their edge on the floor.

**The next step: the roundings made again (mitcad#5411).** The bundle
check with port patches 5018 and 4956 got past the removals: all five
groups come away (F70, F68, F66, the foot group F24 with 7 corner
patches, and F22 with F18 and 4 corner patches, 18 faces, at a reach of
15 mm), and the chain is offset (-0.1 mm). OffsetFaces1 then falls back
where the roundings are made again: the first, F18 (radius 5, layer 0),
finds no edge between its sides, each far wall's upper strip
(`F13:side(c56…)`, `F13:side(c54…)`) and its chamfer (`F15:chamfer`,
`F14:chamfer`). The send-back run's trace shows that no face of the
offset body carries any of those four names, at either wall, and the
side walls beside them come out in two pieces each. In the OCCT lab:

- Both walls' groups removed at once, as the offset removes them (a
  reach of 15 mm and the kernel's own), give the same faces at both walls
  (the second mirrored onto the first): 47 mm³ taken, valid. The faces
  F18's and F22's roundings joined meet again at both walls: the chamfer
  with the wall's upper strip and both side walls, and the upper strip
  with the side walls and the top.
- The offset's exact input (the run's `MITCAD_OFFSET_DUMP`, 289 faces)
  has at both walls the foot rounding (104.8 mm²), the chamfer
  (393.9 mm², 15 degrees off vertical, up to z 15) and the upper strip
  (80 mm², z 15 to 17).
- The kernel's own offset of the pockets' faces running along z, -0.1
  each, keeps both faces at both walls (the strip meets the chamfer at
  z 14.63), valid.

So the removals, and with them port patch 4956, give what the
roundings need. The names are lost in the offset of the chain or in its
naming, which is mitcad#5411. The run printed only the chain's trace
lines, not the way the chain was offset. The narrow tests
`cli.f3d_plate_feet_rounding.<content id>` now ask for OffsetFaces1 past
every removal: parametric and verified, or falling back only with that
reason (since the overlap fix above they ask for it parametric and
verified only). A refused removal or any other reason fails, and so does any
other item falling back or coming in partly. On a failure they print
every offset and shell trace line and the rounding whose sides do not
meet (with `MITCAD_IMPORT_TRACE`, `MITCAD_SHELL_TRACE` and
`MITCAD_DRAFT_TRACE` set).

| Group (`98a29231`; `24523ade` the same) | Achieved / target | Cause of the gap |
|---|---|---|
| first wall's gap filling the same as the second's (faces trimmed, mirrored) | 7 / 7 adjacent faces (the floor's pieces differ only at the design's own corner) | |
| first wall's removal valid, no edge above 2 mm | 1 / 1 (before: valid, edges 2.3 to 2.9 mm) | |
| first wall's removal taking the second's volume | 26 / 22 mm³ (before: 134 added) | the input's foot corner vertex, from the removal before it (port patch 5018) |
| both walls' groups removed at once giving the same faces at both walls | 1 / 1 (47 mm³ taken, valid; the faces F18's and F22's roundings joined meet at both walls) | |
| OffsetFaces1's removals of its roundings passing on the design | 5 / 5 groups (the send-back run of bundle-dev-993) | |
| far walls' upper strips and chamfers in the offset's input | 4 / 4 faces (both walls the same) | |
| OffsetFaces1 parametric and verified | 0 / 1 | the far walls' upper strips and chamfers lose their names in the offset of the chain, so F18 is not made again (mitcad#5411) |

## Other definitions of a patterned cut tried on the bodies it cut (mitcad#4920)

`cli.f3d_cusp_profile_rounding_chain` (rank 151, `fc4f1709`) took about
185 s where the bundle check ran it on a cluster node, and 308 to 462 s
where it ran on the check's own machine beside the other tests (CPU time
440 to 490 s on a node, 570 to 670 s there). Its largest step by both
clocks is C-Pattern12 (item 137): 30 s of import time, 69.5 s of the wall
clock in the trace of a run at 366 s. The pattern copies two cuts
(Extrude38 and Extrude39) and gives no state, so the import tries their
other definitions (`with_other_profiles`): each is first evaluated alone
to see whether it changes the cut's own bodies (`changes_own_bodies`,
mitcad#2966). The other definitions are kept without participants (a
copy of a cut limited to some bodies acts on those only), so each of the
eight was a cut of every body of the design, two of them of 1239 faces:
about 6.5 s each on that machine, 52 s in all, and every one changed the
bodies. The accepted cuts, limited to the one body they act on, had taken
0.03 s.

The first check now gives the other definition the accepted one's
participants (`limited_to`). A cut acts on each body apart (its pieces
are those of each target lump), and the accepted cut left every other
body as it was. So where the limited cut evaluates and leaves those
bodies otherwise than the accepted one, the cut of every body leaves them
otherwise too, and the definition is passed over on that cheap check.
Where the limited cut leaves them the same (another region in material
the cut does not reach there) or fails, the check of every body runs as
before. Joins are not limited: a join may make one body of several.
Unit tests: `limited_alternative_tests` in `core/import-replay/src/lib.rs`.

## The open-arc text after its fix: which run shows it (mitcad#5628)

Follow-up of "A text that faces away from its open arc". After the fix
reached dev, the report #1997 design's Extrude19 (#26) was said to fall
back as before: the same volume to four places (−18.5707 mm³ against the
file's −23.8486), its letters still split by the face's inner edge at
46 mm. Those lines came from the row's files in a check worktree, written
by two later bundle checks whose branches were cut from dev before the
fix was merged. The one bundle with the fix that ran the row passed it
(the row is a diagnosis row, so it does not fail), and its files had been
overwritten by then. So no run of the fix had been read.

Read again from the file, each step of the fix holds for this text:

- The text's path constraint (class `9D30FCDC`) names its path as an arc
  record (`F0130424`), so the round's check of the path's class lets it
  through.
- It keeps 24 placements for the 24 characters (the two spaces have
  theirs). Each one's up lies within 4° of the direction away from the
  arc's centre (the cosines 0.9976 to 0.9998), its pen 57.60 to 57.72 mm
  from the centre. The arc is the upper half of a circle of 50 mm about
  the sketch origin, with its start and end points, so it is no whole
  circle. So `_f3d.pathUpOutward` is written, and `isAbovePath` is true.

The replay's trace now says how a text lies on its path (`import: text tN
along cM: whole circle …, above …, up away from the arc's centre …;
flips …`). A run of the design shows whether the flag reached the
replay and where the letters stand.

One run of the design with the fix (a debug build of the branch, the
trace on) shows that it did:

- The trace line reads: whole circle false, clockwise false, above true,
  up away from the arc's centre true; flips x and y, centred. So the
  text is turned half round and stands outside its arc.
- The file's letters lie in the sketch's plane, up to 0.0905 mm from the
  installed font's, so they pair. The text's profiles select 21 regions, the 21 letters, exactly, of the
  sketch's 28.
- Extrude19 (#26) comes in parametric, verified, its text drawn with the
  file's own letters. The body after it measures 401435.5250 mm³ against
  its state's 401435.5379 mm³ (3.2e-8), with the same area and centre of
  mass to the printed places.

The design's other base features (#7, #8, #11, #18) are unchanged. Their
causes are in the row's comments.

## The items that leave more faces than the file's (mitcad#5658)

A design whose every item lies within the geometric tolerance of its
history state can still end with more faces than the stored bodies:
pieces of a face the file keeps whole, or faces the file does not have.
The deviation trace (`MITCAD_IMPORT_TRACE_DEVIATION`, a row's `deviation
trace: yes`) names the faces only one side has at the first departure
(mitcad#5353), and with no departure it named none.

The trace now also counts each traced item's faces against its state's.
After an item whose bodies have more faces than its state, by another
number than after the item before, `<item>: more faces than its history
state <s>: <replay> against <state>, <n> more (<m> after the item before)`
counts the faces only one side has (paired as at a departure) and the
faces paired with a face of the same area and place on a surface of
another kind (a rounding's B-spline face where the file has a torus), and
one line per face, at most 40 a side, `<item>: more faces: only in the
replay: …` (or `only in the state`), gives its surface kind, area, box,
distance from the farthest points and surface, as a departure's lines do.
At most six items are so traced: the first item with extra faces and each
that changes them (`trace_extra_faces` and `surplus_changes` in
`core/import-replay/src/departure.rs`). The designs test prints them in a
part of their own (`surplus_trace` in `tools/cli/f3d-designs.cmake`):
`f3d designs: <id>: the first item with more faces than its history
state: <item>`, then the lines, at most 300; or one line saying no item
has more faces.

The ring with fins of the mitcad#5353 and mitcad#5400 sections
(`49ccc315`), its final first body at 257 faces against the file's 228,
read from the face count lines of a bundle check's kept trace:

- The circular pattern #31 is the first item with more faces: each of the
  seven copies' full round (five faces) in two halves, 35 more; the next
  items join them, so none of them stays.
- The outer rim's rounding #35 makes, at each of the eight mouths, a face
  of 303.39 mm² with two strips of 0.57 mm² beside it, each on a B-spline
  surface of its own, where the file has two faces of 151.94 and 152.58
  mm²: 8 more. Faces of other surfaces are not joined (that would be new
  geometry), and one face would still not be the file's two.
- The inner rim's rounding #36 continues those strips: at each mouth a
  face of 268.44 mm² and two of 2.88 mm² on one surface, kept apart where
  its contact passes from #35's strip onto #35's middle face (mitcad#4542),
  where the file has two faces of 136.80 and 137.37 mm²: 8 more; and 13
  small faces the file does not have (eight of #36's rounding of 0.02 mm²
  or less, five of under 0.08 mm²).

The cause of the 29 is #35's strips. Joining #36's pieces would make one
face where the file has two at each mouth, so the join is left as it is
and the row's face difference stays; the boxes of the new lines place
the strips and the file's faces for the rounding's own fix.

## A text embossed on a cone: its letters' walls whole (mitcad#5615)

With the text standing on its arc, the ring's #10 Emboss1 is read and
matches its history state within 0.000007 mm (bundle-dev-1080), but the
body after it had 379 faces against the state's 324, and the final body
391 against the file's 335. Every extra face was a B-spline wall: the
faces only the replay had were the file's letter walls in two pieces, a
large one and a sliver (1.739 mm² as 1.706 and 0.033, 2.400 as 2.369 and
0.031), down to 0.000 mm². The emboss's regions are the letters cut into
pieces by the sketch's other curves, the projected rim of the cone and the
arc; Emboss wrapped each piece by itself and fused the pieces, so the
walls between pieces went, but each letter's outline kept a vertex, and
its wall a seam, wherever one of those curves crossed it. The file's
emboss of the text profile keeps each letter whole.

The wrap now makes one face of the regions that share a piece of a curve
(their faces fused, the pieces between them gone, the other edges left as
they are) and joins the pieces of one curve that then meet end to end,
their tangents and curvatures continuing, into one edge (the pieces'
B-splines concatenated; a loop of pieces of one closed curve keeps one
vertex). The joints between the splines a letter's outline is drawn with
stay: they lie within one piece (one name), and a cut that falls on one of
them leaves two splines whose curvatures differ there. Each joined edge
grows one wall, named after all its pieces. Regions apart from the others
wrap as before. On a cylinder the same holds. This is how the profile is
drawn, not a removal of small faces after the boolean.

The fuse that merges the regions must not join edges itself: its
simplification concatenates every two B-spline edges whose tangents
continue. A first version let it, and the ring came out with 168 faces
after #10 against the state's 324 (bundle-dev-1084): the 192 faces only the
state had were the small walls of the letters' splines (0.08 to 1.06 mm²),
the 36 only the replay had the larger walls that took their place (up to
6.6 mm²), the volume the same. The merge now unifies the faces only
(`detail::merged` with `join_edges` false).

With the letters whole the body after #10 has the state's 324 faces, but
the final body had one more than the file's (336 against 335), from #12
Extrude5: two of its profile's lines along one wall lie 0.78e-6 mm apart
(a corner where three regions of the sketch meet), and the extrusion's
same-surface join, which takes planes within 1e-6 mm for one, refused the
joined wall as not valid: the merge writes the edges' curves on the joined
plane but leaves their tolerances at 1e-7 mm, so the edges of the piece off
it lay off its surface. The join now gives the edges of faces joined from
pieces on parallel planes (normals within 1e-9 rad) that lie off their
surface within twice its tolerance for one surface that distance as their
tolerance, their vertices at least as much, before it checks the joined
faces (`edges_on_joined_surfaces` in `geometry/src/face_join.cpp`; on the
join's own copy). Only those: planes that turn by more than that are
joined or refused by the rules that group them, not made valid here. A
design whose extrusion's sides lie 3.27e-9 rad apart, which the file keeps
in six faces, lost three of them while this covered every joined face.
Test: `geometry.join_planes_a_hair_apart`.

The inputs of three items stay inferred, each for a cause in the file:
Revolve1's profile names three curves its sketch no longer has; Plane1's
offset is from a base the decoder does not name outright (an origin or
timeline plane, or a face with a point on it), so its base is found where
the plane lies; Plane2's tangent plane stores no plane its angle is
measured from, so the origin plane and the angle's sense are tried.

Test: `a letter cut in two wraps whole` (`geometry.emboss`: an arch cut by
a line from its base to its top, both halves wrapped onto a cone and a
cylinder, raised and sunk, are the whole region face for face and in
volume; an arch of two splines cut at their joint keeps both walls); the
design's row (`3a5d0119`) runs without a diagnosis, its face counts the
file's.

## Extrude23's side and Chamfer4 of the report #1997 design (mitcad#5727)

Follow-up of "The report #1997 design in a bundle check's trace". No
single import was run: two bundle checks' kept traces of row `b8695c61`
were read. One is bundle-dev-1126's, on dev with mitcad#5628's text, so
Extrude19 (#26) comes in parametric. The other is bundle-dev-1120's
recheck with mitcad#5621, where #7, #8, #11, #18 and #26 come in
parametric.

**Extrude23 (#33): planes a sketch's solve turns apart.** Before Extrude23 the
replay's body and state 22 both have 717 faces; after it the replay has
722 against the state's 721. Among the replay's faces are a plane of
1.53 mm² (Extrude23's side) and one of 26.62 mm² (Extrude21's side and
Chamfer24's bevel on it). The state has one plane of 28.15 mm² there.
The join of faces on one surface after the boolean (`join_same_surfaces`,
`geometry/src/face_join.cpp`) traced why: the two planes lie 3.0e-8 mm
and 1.18e-8 rad apart. That join took two planes as one only within
1e-6 mm and 1e-9 rad (`kOneSurface`, `kOneSurfaceAngle`), and OCCT's
merge after it used the same angle. Chamfer28 (#35) then bevels the edge
across both faces. Its two bevels, 5.9e-9 rad apart, stayed apart too,
so the main body ended with 731 faces against the file's 729. Where the
stored body comes in before Extrude23, the neighbour is the file's own
face, and the faces end as one (729 against 729, mitcad#5689).

**The join judges two planes by their faces (owner's direction).** The
corner's shift, 3.07e-7 mm, lies within the join's distance tolerance
(1e-6 mm); only its angle test kept the planes apart. An angle limit is
too strict for small faces and too loose for large ones: 1e-9 rad parts
two planes by 3e-6 mm over 3 m, while 1.2e-8 rad over a few millimetres
parts them by less than 1e-7 mm. The join now takes two faces on planes
for one where each face lies within 1e-6 mm of the other's plane at the
corners of its bounds in its plane's parameters, whatever the angle
between the planes (`one_plane_over_faces` in
`geometry/src/face_join.cpp`). The merge then gets the group's widest
angle, and the joined face's edges get their distance from its plane as
their tolerance (`edges_on_joined_surfaces`, now for every group of
faces on one plane over their bounds). Extrude23's side and the plane
beside it, and Chamfer28's two bevels across them, lie well within
that, so the main body has the file's 729 faces and the row's face
difference is 0. `geometry.join_planes_over_faces` holds the rule: level
tops join, tops 1.2e-8 rad apart over 50 mm join (6e-7 mm at the far
end), tops 4e-8 rad apart over 50 mm stay apart (2e-6 mm), and so do
tops 5e-10 rad apart over 3000 mm (1.5e-6 mm), which the angle limit
joined.

An earlier round of this ticket tried the same distance with the angle
capped at 1e-7 rad. Another stored design then ended with 98 faces
against the file's 105. That file holds a plane that rises 1.45e-7 mm
over 32 mm (4.5e-9 rad) beside a plane exactly level, as two faces, and
the replay builds them 3.27e-9 rad apart. Those planes lie within
1e-6 mm of each other over their faces too, so the rule joins them; the
owner's direction takes that. A later bundle check with the rule confirmed
it on that design's row. Its run on the angle limit traced 103 pairs of
planes left apart, all 0 to 1.7e-7 mm and 1.0e-9 to 3.9e-9 rad apart.
They are sides of sketch lines and walls beside them, and the replay
builds them as the file does: where its line rises 1.45e-7 mm the file's
too, with the sketch's y axis opposite the body's. The file keeps those
faces apart, but the pair it has as one here is the replay's 3e-8 mm and
1.2e-8 rad apart. So neither a distance nor an angle separates the two
cases: the file's planes that stay apart are closer than the replay's
that join. The other row's face difference is 5 since then (98 faces
against 105, 2 of them the file's splits and slivers).

The deviation lies in Extrude23's sketch. Its side comes from a line
whose end it shares with the line before it. That corner is a point the
sketch puts on the edges of the face it lies on. The snap of linked
curves then finds the line's own edge, whose projection would put the
corner 3.1e-7 mm elsewhere. The corner is already placed, so the line
keeps its stored position, and it becomes a projection of that edge.
The solve then moves the corner by 3.07e-7 mm toward that edge's end.
That turns the line by about 1.2e-8 rad. The face then lies off the
plane of Extrude21's side by at most 1e-7 mm over the two faces, which
the join above now takes for one plane.

**Chamfer4 (#16): built on the stored body, failing on the replay's.**
On dev, Chamfer2 (#11) falls back, so Chamfer4 runs on a body built on
the stored state 7 body: 224 faces before it, as the file's. It comes in
parametric there in 0.52 s. Where Chamfer2 comes in parametric
(mitcad#5621), Chamfer4 runs on the replay's own body: 230 faces against
224. Its three attempts then run out of time. As given, the kernel's
chamfer gives a face whose outline crosses itself at the bottom rim,
2 mm up on the outer cylinder of radius 61.75 mm. The next attempt finds
no start for the bevel along an edge between Extrude4's side and
Extrude1's outer side. The tries past the narrow faces build nothing.

The first deviation is not where Chamfer4 fails. The six faces only the
replay has are the slits' walls, Chamfer9's and Chamfer2's bevels beside
them, and slivers of 4e-9 to 0.003 mm². They all lie at the slits and
the grazing corner (x −43 to −28 mm, z 40 to 112 mm), or at x 31.7 and
x 49 mm between z 15 and 40 mm. None lies near the bottom rim. Chamfer4's
edges there are found by their names on both bodies, and on the stored
body the replay's result lies within 0.001 mm of state 12 at that rim.
So the faces those failures name differ from the stored ones in a way
the face counts do not show. What differs there is still open. A later
bundle's run, with Chamfer9, Chamfer15 and Chamfer2 parametric, shows
the same two failures: a face whose outline crosses itself at
(-61.22, -8.06, 2), then no start for the bevel along the edge between
Extrude4's side and Extrude1's outer side. The faces that differ from
the state before Chamfer4 are the slits' and their bevels', and three
faces, a cone and two planes, that first differ after Chamfer15 and
match the state's within the tolerance (areas 2.059, 7.163 and
14.270 mm² against 2.056, 7.268 and 14.022). The first
deviation on that path is Extrude2's grazing corner (0.12 mm along its
line, above). The bundle check keeps no dumps of the probe, so the
chamfer could not be run on Chamfer4's inputs. The
row's probe now also dumps Extrude23, and its dressups folder keeps
Chamfer4's inputs with its stored states (`T16-*`): run the chamfer on
`17-Chamfer4.replay-before` and `17-Chamfer4.state-before` in DRAW, and
compare the faces at the bottom rim.

## Fillet-chamfer ranks 158 and 161: the U of the frame read (mitcad#5027)

The second round of mitcad#5027 on Extrude43 (item 125 of `de7b8b9d` and
`a9e82a9a`). After the first round the pocket above the arc was read, but
the U of the frame (`c23 2/2 <-, c8 2/4, c24 1/2 <-, c21 2/2, c44 2/3,
c26 3/4 <-, c26 2/4 <-, c28 1/1 <-, c20 2/2, c22 1/2, c32 1/1`) was not:
its walked readings stopped at `TooMany` (count 0) in the check slot's
trace of 21.12.2026, so none was tried.

**Why it ran over the limit.** The arc c8 is cut by the sketch into 7
pieces, c21 and c20 into 4, c44 into 3, and each such record can also be
nothing: 8, 5, 5 and 4 readings. The records the loop's own cuts number
(c23, c22 and c28, each meeting such a piece at one end only) were read as
any of their curve's pieces too: 4, 3 and 3. Together that is 28,800
readings, above the 4096 tried.

**Why none of them would have closed either.** c26's records were held to
their numbered pieces, because c26 3/4's lower end meets c44's piece as
the sketch's cuts number it. c26 is cut as the file counts (c28 at y =
-33.94 mm, the arc at -37.66, c44 at -39.94): piece 3 is the stretch from
c44 up to the arc, walked up. In the file's loop the arc (radius 85.6 to
86.5 mm) crossed c44 at x = 76.16 mm, the loop went along c44 to c26
(c44 2/3) and up c26 from there. The arc is 85 mm now and does not reach
c44 (it crosses y = -39.94 at x = 75.03, left of where c44 begins at 75.7).
Walked up, piece 3 begins where c44 and c26 meet. Nothing can arrive
there: c44 begins at 75.7, where c21 begins too and is walked away from
it, and c26 below c44 has no record.

**The rule.** A record that the loop's own cuts number as the file counts
is its numbered piece. Its curve is cut where the file had it, also where
the cut moved with the edit (c23 now ends where the smaller arc crosses
it), so it is not read as any other piece. The one exception: the record
next to it on its curve (the piece before or after it, walked the same
way, sharing an end) may take that record's piece, counted once, where its
own other end meets no piece of another record the loop's own cuts number
(`profiles.rs`, `readings`, `neighbour`). The two records are then one
stretch of the curve, and the cut between them moved. c26 3/4's lower end
meets only c44's piece as the sketch's cuts number it, so c26 3/4 may be
read as c26 2/4's piece: the loop now leaves c26 where the arc meets it.
c26 2/4 itself meets c28 and stays.

The U then has 8 × 5 × 5 × 4 × 2 = 1600 readings. Walking every piece as
its record says, only these close:

- The bottom: c23 from the left arm to the arc; the arc up to c21 (the
  arc's record as that piece, or a stretch along the arc that closes its
  gap); c21 walked left from the arc to c22 (its record as one of the two
  pieces between them with the other closed along c21, or as nothing with
  the whole stretch closed along it); c22 up to the rung c32; the rung; c24 down.
- The arm: c28 to c20; c20 down to the arc; the arc up to c26; c26 up
  (both records as piece 2).
- c44 as nothing.

Every other reading leaves an end that nothing can arrive at or leave.
The c26 3/4 piece cannot be reached. Turning the bottom up c20 instead of
c21 leaves the arm nothing to turn onto the arc with. The arc carried
past c21 to c26 crosses ends of the loop. Every closing reading selects
the bottom (its two regions either side of c1, 67.6 and 8.0 mm²) and the
arm inside the arc (4.7 mm²): the regions the file's state 449 adds. The
corner beyond the arc (1.3, 0.03 and 1.4 mm²) is already material in that
state, and no reading selects it.

Narrowing the readings of numbered records matters for the result too,
not just for the count. With the outer bottom's record read as its piece
left of c1, a gap closed along c1, and c44's record read as nothing, the
loop's left end closes on its own, leaving the bottom out. Readings that
disagree like this would have been refused.

Tests: `profiles::tests::a_frames_u_whose_arc_now_cuts_it_in_two_is_read_with_its_side_as_one_stretch`
(the U with its sketch's curves in cm as the file has them, the arc
linked: the bottom's two regions and the arm, exactly; with c26 3/4 walked
down, against c26 2/4, not exact; the loop's cuts that the records
disagree with), and `cli.f3d_mirror_features_order.<content id>`, which
now fails where Extrude43's inputs are not read. The pocket's and the L
band's tests of the first round need no numbered record read as another
piece and select as before.

## Chamfer4 of the report #1997 design on the replay's body (mitcad#5839)

Follow-up of the section above. No import was run. Two bundle checks' kept
files of row `b8695c61` were read: the probe's trace, the dressup dump's
`T16-*` bodies (the replay's body before Chamfer4, 230 faces, and the
file's stored states 11 and 12) and the item dumps. The chamfer was run on
those bodies in the OCCT lab (DRAW, the case
`5839-tooth-tangent-chamfer`).

**The six extra faces lie elsewhere.** Before Chamfer4 the replay has 230
faces and the file has 224. The faces only the replay has are the slits'
walls that Extrude2 (#5) and Extrude8 (#6) leave at x 49 mm and x 31.7 mm,
z 15 to 40 mm. They measure 4.2e-9 to 0.003 mm², where the file has one face
of 4.3e-6 mm². The other one is Chamfer2's (#11) bevel at the grazing corner
in two pieces (8.34 and 42.87 mm² against the file's 51.20). Three more
faces there are split a little differently but count the same. All of them
come from Extrude2's grazing corner (above). None lies at the rim.

**At the rim the bodies are the same.** Extrude4 (#15) puts 26 ribs on the
outer cylinder (radius 61.75 mm). Each rib stands 1 mm out, its outer face
62.75 mm from the axis, from z 2 to z 107 mm, and two of them are halved
by the body's cut plane. Chamfer4 bevels the outer bottom and top edge of
each rib by 1 mm (58 edges). The rib at -172.5 degrees, the one the trace
names, has the same planes, vertices and cylinder on both bodies, to
1e-10 mm. Only the tolerances differ: the replay's edges and vertices are
at 1e-7 mm, the file's at 1e-4 mm.

**Where the kernel's chamfer fails.** The bevel's contact on a rib's end
lies 62.75 − 1 = 61.75 mm from the axis. So it touches the cylinder's arc
at one point, the middle of the rib. The file's state 12 splits the end
there into two faces that meet at that point. A half rib keeps one face
that ends in a point at the cut plane. OCCT's chamfer leaves each end as
one face whose outline touches itself (BRepCheck: a self-intersecting
wire). It does so for all 46 full ribs, on the replay's body and on the
stored one alike. At the half ribs it joins the contact's end to the arc's
vertex 0.002 mm away. The point the error names, (-61.2207, -8.0599, 2),
lies 1 µm from the touching point at -172.5 degrees. With floating-point
noise of about 8e-15 mm, the contact line there crosses the arc twice, about
2 µm apart.

**Why the stored body built and the replay's did not.** A dressup's result
that OCCT's check rejects is healed (`healed()`, geometry/src/dressup.cpp).
Healing the whole result splits each pinched face in two at its point and
sets the half ribs' vertices right. On the stored body that gives a valid
solid with the file's 320 faces (Chamfer4 parametric in 0.52 s where
Chamfer2 fell back). On the replay's body, the same healing also reversed
the outer wire of the flat face at z 15 mm. That face runs into the slit
of Extrude8, whose mouth is 0.00009 mm wide. The result stayed invalid,
and the tries past the narrow faces after it built nothing in the item's
time. Healing the replay's body alone, before any chamfer, breaks that face
the same way. The step that breaks it is ShapeFix_Face's orientation of
the wires. That face is not one the chamfer changed.

**The fix.** The whole result is healed first, as before. Where that gives
no valid result and every fault the checker finds in it lies in a face the
dressup left as it was in the body (healing broke that face, here the one
at z 15 mm), healing now goes to the faces the dressup made or changed
alone, and leaves the faces the body had as they were. The changes to the
edges and vertices of the healed faces are carried into the faces beside
them. Where a fault lies in the dressup's own faces, nothing is healed, as
before. (Healing the changed faces there too, the crease rounding of
`geometry.fillet_crease_two_walls` came out valid but 0.17 mm³ off in two
bundle checks, first or after the whole result alike; without it the
fillet's later ways build it exactly.) On the replay's
body this gives a valid solid with 326 faces
(the file's 320 and the six above) and 400021 mm³ (the file's state 12:
400020.647 mm³). On the stored body it gives the file's 320 faces, as
whole healing does. `geometry.chamfer_rib_tangent_contact` holds the case
on a half cylinder with three ribs and a half rib. Each full rib's end
must come out in two faces meeting at the point, and the half rib's in one.

**What follows.** No item falls back now, so the replay's own body goes on
past #16 with the six faces only it has. Row `b8695c61` therefore allows a
face difference of 6 and drops `replay matches: yes` until the slits are
gone at their cause (mitcad#5849).

## Sides of two sketch curves a hair apart (mitcad#5840)

Follow-up of "Extrude23's side and Chamfer4 of the report #1997 design".
No import was run: the traces two bundle checks kept of rows `fc4f1709`
and `b8695c61` (dev with the distance rule of mitcad#5727) were read.

**What the file keeps apart.** In `fc4f1709` the plate has 98 faces
against the file's 105 since the distance rule. The faces it joins and the
file does not are all at Extrude32 (#121), and the state after Extrude33
(#123) shows the same pairs. The replay's face names and the sketches'
curves as the replay draws them show what they are:

- The plate's wall, the side of a line of Extrude31's (#119) sketch, beside
  the side of a line of Extrude32's sketch. The second line is a projection
  of the wall's edge, but the file stores it 3e-8 mm off that edge, 1.0e-9
  rad turned. The file has these as 41.85 and 22 mm² faces.
- The sides of two lines of Extrude32's own sketch. One is exactly level,
  the other rises 1.06e-7 mm over 32.35 mm (561 and 355.82 mm²).
- The side of a line rising 1.12e-7 mm over 34.25 mm beside the side of
  a level line of the same sketch. The level side is also joined with the
  plate's walls, made from level lines of Extrude31's sketch (376.75 and
  659.36 mm²). The file joins those exactly level sides across the two
  extrusions, but not the side of the rising line.

The replay draws these sketches where the file stores them. Their solves
move no point by more than 2.4e-7 mm, and the file's own faces rise as
the replay's do (mitcad#5727 found the 1.45e-7 mm rise over 32 mm in the
file's stored face). So each turn between these planes is the file's own:
the file keeps the sides of two lines apart unless the lines lie on one
line.

**What the file has as one.** In `b8695c61` the pair is Extrude23's side
of its sketch's line `c20` and the face beside it. That face is Extrude21's
side joined with Chamfer24's bevel, named for both. The file stores the
line from (37.5000010639, 7.5970412550) to (32.5000013708, 6.5970413164)
in its sketch's coordinates: a slope of 1 in 5 to 1e-15, the bevel's. The
line's end is also the end of a projected arc. The replay locks the
projections to its model's edges, so its solve moves that end by
3.07e-7 mm onto the arc's end, at x 32.5000010639. That turns the line by
1.18e-8 rad off the bevel. The deviation is the replay's here, not the
file's. The face beside it is not only a sketch line's side: a chamfer
made it with one.

**The rule.** The owner's distance rule stays the test of one plane for
every pair: each face within 1e-6 mm of the other's plane over its bounds
(`one_plane_over_faces`). Two faces that are only sides of two different
sketch curves also need their planes within the 1e-9 rad the join takes
for other surfaces (`kOneSurfaceAngle`), or they stay apart. Only sides:
every name `F:side(c…)`, no rounding's, chamfer's or stored face's name on
either face (`only_sketch_curve_sides`, `sides_of_two_sketch_curves` in
`geometry/src/face_join.cpp`). Pieces of one curve's side, and a side
beside a face another operation made, are judged by the distance alone.
Under the import's trace, the join prints the pairs this rule leaves apart
("sides of two sketch curves on planes … rad apart left apart").
`geometry.join_planes_over_faces` holds the rule:

- the sides of two curves 3.3e-9 rad apart over 32 mm stay apart;
- level sides of two curves join;
- a side 1.2e-8 rad off a face named as a side and a chamfer's bevel joins;
- two pieces of one curve's side 3.3e-9 rad apart join.

So the plate of `fc4f1709` has 104 faces against the file's 105 again
(face difference 1). `b8695c61` keeps its 729 faces: its pair has a
chamfer's face on one side, and Chamfer28's (#35) two bevels across it
are a chamfer's faces.

What would leave `b8695c61`'s line as the file's: its solve keeping the
end that a line and a projected arc share where the file stores it,
3.07e-7 mm off the arc's end, rather than on the replay's edge. Its side
would then lie on the bevel's plane as in the file.

## The hairline slits of the report #1997 design: Chamfer17's strip (mitcad#5849)

Follow-up of the two sections above. No import was run. The traces that
two bundle checks of row `b8695c61` kept were read (the row's run and its
probe, bundle-dev-1164).

**The first face that differs is Chamfer17's (#3), not Extrude2's.** The
replay matches the file face for face up to Extrude14 (#2, 17 faces each).
After Chamfer17 the replay has 19 faces and the file's state 3 has 20. The
missing face is a plane of 0.0027 mm² at z 15, from x 49 to x 49.00009 and
y 0.09 to 30 mm. Extrude14's top at z 15 runs from the bore's edge at
x 46 to Extrude1's straight wall. On the arc that wall is the bore of
radius 49, and on the straight part it stands at x 49.00009. Chamfer17
bevels the edge at x 46 by 3 mm. So on the arc its contact lies on the far
edge, and on the straight part it stops 0.00009 mm short of the wall. The
file keeps that 0.00009 mm as a face.

The geometry kernel fails the chamfer as given, and the chamfer goes on past
the narrow face (mitcad#1232). There, a strip narrower than 0.1 % of the
chamfer that is left beside its bevel is taken away with the face
(`without_strips`, mitcad#1783). The defeaturing grows the bevel up to the
wall, to z 15.00009. That matches what follows. Extrude2's state 4 then
differs by that face only, apart from the grazing corner (41 faces against
42). Extrude8 (#6) cuts the strip slit (x 49.00009 to 49.00018) and the
half ring down to z 15, where the file's floor joins the strip to one face
of 0.0337 mm² (0.031 + 0.0027). The replay instead leaves a wall 0.0001 mm
high at x 49.00009 and two end faces at y 0.0948, three of its five extra
faces after Extrude8 (46 against 41).

**The fix: an importer's chamfer keeps the strip.** Where the document has
an importer's join tolerance (mitcad#298), the chamfer asks the kernel for
`chamfer_keeping_strips`. A bevel built at its exact size past a narrow
face keeps the strips it leaves, when each is at least 1e-5 mm wide. That
is the same distance within which the import's joins take two planar faces
as one (mitcad#5072). Narrower strips are the replay's own rounding and go
as before. The model's own designs keep mitcad#1783's rule. Tests:
`geometry.chamfer_keeping_strips` and
`an_importer_s_chamfers_keep_the_strips_their_exact_size_leaves`
(`core/model-tests/files`).

**What is left (not shown in the traces).**

- The two faces at x 31.7 mm after Extrude8: a piece of the bore of radius
  49 between x 31.66161 and 31.66167, and Extrude8's side wall on the
  sketch line `c82` (0.0019 and 0.003 mm², z 15 to 40). The half ring
  region Extrude8's area search chose (`r{c60[c71,c70+c89],…,c80[c70,c82],
  c82[c80,c70]}`) runs from `c70` along `c80` to `c82` and back, so a small
  region of the sketch beside it is left out. The file's cut takes it (its
  state 5 has no wall there, and its cylinder of radius 49.00018 runs
  whole from z 15 to 112). That region's area is about 1e-8 mm², far below
  what the volume can tell. Its curves are not in the trace. The probe now
  also dumps Extrude8's and Chamfer17's bodies to find them.
- The grazing corner: Extrude2's line `c101` lies about 1e-4 rad off the
  file's face (normal (0.4926, 0.8702) against (0.4925, 0.8703)), and its
  corner with the arc `c97` moves 0.12 mm along it. Chamfer2's bevel there
  comes in two pieces. The line comes from Sketch2's solve. Its first
  deviation is to be read from the sketch's points against the file's
  edges.
- The file's piece of the bore of 4.3e-6 mm² at x −49 (z 15) has no
  counterpart in the replay.

## The last three extra faces of the report #1997 design (mitcad#5944)

Follow-up of the section above. No import was run. Read from the traces
the bundle checks kept of row `b8695c61`: bundle-dev-1167's (with
mitcad#5849, Chamfer17 keeping its strip: "past the narrow faces: the
strips its exact size leaves kept") and bundle-dev-1179's and 1180's,
whose trees did not yet hold mitcad#5849 (Chamfer17 19 faces against 20,
733 against 729 at the end, under those rows' `face difference: 6`).

**The grazing corner is Extrude2's profile, not Sketch2's solve.** The
solve moves Sketch2's points by 8.6e-10 mm at most, so its lines are the
file's. Sketch2 has two lines `c96` and `c101` 1.3e-4 rad apart that start
0.0002 mm apart on the circle of 44.5 mm (joined there by the short line
`c99`) and both end on the arc `c97`, `c101` 0.12 mm farther along it. They
bound a wedge of 0.0035 mm², at most about 0.0009 mm wide. The file's
state 4 has its side wall on `c96` (the plane of 496.70 mm² from (−41.729,
−15.457) to (−35.725, −18.855), `c96`'s own ends), so its profile holds the
wedge; the probe finds it so too (state 4, side 1: 0 → 1). The replay's
side wall lay on `c101` (505.50 mm²), 0.25 mm³ short of the state (413387.10
against 413387.35 mm³: 0.0035 mm² over the 72 mm). The probed set holds the
wedge with the half ring (0.028 mm²) and the strip (0.0027 mm²) the file
left out, all three narrower than the tolerance (`slivers_among`). With all
three it came 2.2 mm³ over and 26511 mm² short of the state's area; without
any (mitcad#5500) it was taken, without the wedge.

**The fix: the change chooses among the slivers.** A probed set with more
than one sliver now also comes with only the slivers whose areas, with the
wider regions', make the area the item's change asks of the sketch's
regions (`slivers_by_area`, `RegionSet::variants_keeping`), between the set
with all of them and the one without: where one such choice comes within
half the smallest sliver's area of that area, and it is neither all of
them nor none. Here the wedge alone: 0.0035 against the half ring's 0.028
and the strip's 0.0027. Test:
`a_speck_among_the_slivers_leaves_the_choice_to_the_others`
(`core/import-replay`). The bundle check's trace shows the choice ("kept by
the area the change asks for").

**Extrude8's tip at x 31.7 mm.** The left end of Extrude8's half ring is
crossed by the line `c80` from the centre and the line `c82` at x −31.66167
in the sketch; their corner lies at a radius of 49.00009 mm, inside the half
ring (49 to 49.00018 mm), 9e-5 mm outside the arc `c70`. So the arc, `c80`
and `c82` bound a triangle of about 3e-9 mm² (sides 6.4e-5, 9e-5 and
1.2e-4 mm). The half ring's region goes round it (`c70[c77+c81,c80],
c80[c70,c82], c82[c80,c70], c70[c82,c69]`) and the region inside the arc
there is bounded by `c70[c80,c82]`, but the triangle is none of Sketch2's
33 regions, so no profile can take it, and the cut leaves it standing: the
piece of the bore and the wall on `c82`. The mirrored corner on the right
(`c77` and `c81`) lies on the arc within 1e-6 mm and leaves none. Why the
sketch's region arrangement (`core/sketch/src/regions.rs`) gives no face
for the triangle is still open: it needs the arrangement run on Sketch2's
solved curves (the coordinates are in the trace's curve lines).

**The bore pieces of 4.3e-6 mm² at x ±49 mm.** They are Extrude8's in the
file: state 3 (Chamfer17) and state 4 (Extrude2) have neither, state 5 has
both (`cylinder 0.000` twice), at y 0 to 0.0949 and z 14.9999 to 15, where
the hairline slits' floor at z 15 meets the bore and Chamfer17's bevel. The
replay's Extrude8 makes none there. They are where the half ring's and the
strip's ends meet the arc's bevel, so they follow the two causes above;
which edge of state 4 bounds them is to be read from the dumps of
`7-Extrude8.state-after` against `7-Extrude8.replay-after`.

## Ranks 158 and 161: one import per version for their three tests (mitcad#5992)

Six cli ctests imported the two versions of rank 158's and rank 161's
design (`de7b8b9d` and `a9e82a9a`) in full, each on its own, at about
four minutes per import: `cli.f3d_floor_loop_roundings` and its
`.a9e82a9a` test (mitcad#4960, mitcad#5057),
`cli.f3d_mirror_features_order.<content id>` (mitcad#4910, mitcad#4978,
mitcad#5027) and `cli.f3d_relationship_sides_read_<content id>`
(mitcad#4985). Each read a few items of the same report. Now one ctest per
version, `cli.f3d_floor_loop_design.<content id>`
(`tools/cli/f3d-floor-loop-design-test.cmake`), imports it once and runs
the three tests' scripts on that import as its parts. A part is a script
of its own, run as a child `cmake -P`, so its checks and its failure
message are what the old test's were. A failure names each failing part,
the old test and its tickets. Every part runs, also after another part
fails.

The one import carries both traces that the parts read:
`MITCAD_IMPORT_TRACE` for Extrude43's profile lines and the warning
lines, and `MITCAD_TRACE_RELATIONSHIP_SIDES` for the relationship sides.
The report text (standard output) and the trace (standard error) go to
files of their own (the test's work folder `f3d-floor-loop-design/<content
id>/`). The floor loop part reads the report text with the trace's
warning lines after it. Before, that part read both streams mixed
without a trace, and the mirror part read the same text the floor loop
part reads now. The kept report beside the test is as before:
`f3d-floor-loop-roundings-<content id>.json` and `.txt`.

Both versions get every check, as they did when both were found.
`cli.f3d_floor_loop_roundings` took the first version found, so when
only the earlier version was there, it was imported and checked twice.

**Only the items the parts read in the bundle checks.** On the nodes the
two whole imports took 216 to 300 s each in seven bundle checks, as long as
one of the old tests, so the traces cost nothing that shows. (The first
check's 827 and 883 s were a recheck that ran both on the check machine.)
In the kept reports and traces of the earlier version, an import of 232 s,
the time is:

| Part of the import | Seconds |
|---|---|
| reading the file | 4 |
| items 0 to 74, none of them read by a part | 69 |
| items 75 to 136 | 22 |
| Fillet34 (137) | 23 |
| items 138 to 190 | 21 |
| Fillet44 (191), two definitions that both fail | 71 |
| items 192 to 198 | 5 |
| the final bodies compared | 17 |

The later version adds about 33 s for the documents it refers to. Stopping
after the last item read (`--last-item`) would leave out nothing, as item
196 is one of them. So `import-f3d --replay-items` replays only the
stretches the parts read (75-79, 118-137, 145-152, 166-169 and 192-198),
each from the file's state before it (`Options::replay_only`,
`Importer::bring_left_out`: one base feature for the items left out in a
row). The bundle's two tests do that, without the documents referred to and
without the final comparison, which no part reads. By the table that leaves
about 55 s; the bundle check's rows show the time.

What only a whole import shows is checked by
`cli.f3d_floor_loop_design_whole.<content id>`, twice a day: the summary's
counts of all 199 items, the first deviation at item 137, Fillet44's
fallback, retry and time, and the checked items on the replay's own bodies.
Tests of the option: `replay_only_5992_tests.rs`,
`cli.import_f3d_replay_items`, `_refused` and `_no_verify`.

## The triangle beside the half ring of the report #1997 design (mitcad#5975)

Follow-up of the section above. No import was run. Read from the traces
of row `b8695c61` that bundle-dev-1186 (without mitcad#5944) and
bundle-dev-1187 (with it) kept.

**Extrude2 takes the wedge.** With mitcad#5944, Extrude2's probe round
has the area its change asks for (287300.96 mm³ over 72 mm), and of the
probed set's three slivers the wedge alone is kept ("of its 3 slivers,
[...] kept by the area the change asks for"). Its body is 413387.334 mm³
against the state's 413387.352 (0.25 mm³ short before). Extrude8 then
cuts the half ring and the strip, 413386.584 against 413386.577 mm³.

**Why the triangle was no region.** Sketch2 lies on a face, so its
regions are `own_area_regions`': the pieces of the arrangement of all the
curves (the face's edges with them), each replaced by the own area (a
region of the sketch's own curves alone) that holds a point deep inside
it. The area was the first, in key order, whose *sampled* outline held
that point. The arrangement has the triangle (`c70[c80,c82]`,
`c80[c70,c82]`, `c82[c80,c70]`) both as a piece and as an own area. But
the outlines sample an arc every 5 degrees at most: the circle `c71`
(radius 49.00018) is sampled every 4.9 degrees, and at the triangle's
angle its chord lies 0.03 mm inside the circle. So the outline of the
region beyond `c71` (2940 mm², the first key) held the triangle's point,
9e-5 mm outside the arc `c70`. The piece was taken for a piece of that
region, and the triangle's own area, holding no piece, was left out.

**The fix.** A piece bounded as an own area is (the same outer loop of
the same own curves, so the same key) is that area, whatever the sampled
outlines say. Only the pieces the automatic boundaries cut still go by
the point inside them. Tests: `core/sketch/src/own_area_sliver_5975_tests.rs`
(Sketch2's solved curves from the trace, with a face edge round them; the
triangle is a region of the plain arrangement and of the face, and every
own area stays a region on the face).

**Extrude8 takes the triangle with the half ring.** With the triangle a
region, the probe finds it alone: its point below the sketch has material
before Extrude8 and none in state 5. Taken alone it would cut 8e-8 mm³ of
the file's 0.775. Its faces lie within the tolerance of the file's, so the
check would accept it, as bundle-dev-1186 accepted the strip and the wedge
(-0.0278 against -0.7751 mm³). A distance extent's change is at most its
profile's area times the length it sweeps. So a probed set of slivers
alone, smaller than the area the change asks for by more than the 5 % the
area search allows, cannot be the whole profile. The area search's sets
that hold all its regions now come before it
(`area_sets_before_short_probes`, test
`a_probed_set_of_slivers_short_of_the_change_comes_after_its_area_sets`):
here the half ring, the strip and the triangle. Without the triangle, the
half ring and the strip leave it standing: a prism of three faces (the
arc 0.0019 mm² and the walls on `c80` and `c82`, 0.0023 and 0.0030 mm²)
that is not in state 5.

**Still open (bundle-dev-1187's trace).** These are the next deviations.

- Extrude2 makes 41 faces against the state's 42. The state has a wall of
  0.0146 mm² on the line `c99` (0.0002 mm long, from the end of `c96` to
  the circle `c73`, 1.3e-4 rad off `c96`). In the replay that wall is part
  of the wall on `c96` (496.716 against the state's 496.701 mm²). Both
  lines bound the profile there: the wedge and the region beyond `c101`
  are taken, and the region on the other side of `c96` and `c99` is not.
  The trace does not show where the two walls became one. The join of
  planes over faces (`one_plane_over_faces`) needs each face within 1e-6 mm
  of the other's plane, and the wall on `c96` lies 9e-4 mm off `c99`'s.
  The same wall splits Chamfer9's and Chamfer2's bevels at z 40 to 40.78
  in the state (14.02 and 1.49 mm², one face of 15.52 mm² in the replay).
- Chamfer2's cone at z 109.5 to 112 is still in two pieces (42.87 and
  8.34 mm² against the state's 51.20) with the wedge taken. So the
  grazing corner is not its cause.
- The bore piece of 4.3e-6 mm² at x -49 (y 0 to 0.095, z 15) is only in
  state 5. A plane of no area on `c69`'s line at x 49, y 0.0948, z 15 is
  only in the replay. Since mitcad#5944, the bore piece at x 49 is the
  file's. The edges that bound them are to be read from the dumps
  (`7-Extrude8.state-after` against `7-Extrude8.replay-after`, DRAW's
  `binrestore`). The traces give only the faces' boxes.

**A speck among Extrude2's slivers (bundle-dev-1194).** The first bundle
check of the change above ended with 736 faces against 729, the main body
1.98 mm³ short. Its trace shows the first deviation at Extrude2. Once the
triangle was a region, the probe's point inside it had material in state
4 too (and none on the other side of the sketch). So Extrude2's probed
set held four slivers: the half ring, the strip, the wedge and the
triangle. `slivers_by_area` keeps a choice of slivers only when the area
comes within half the smallest sliver's area of the change's. With the
triangle's 3e-9 mm² as the smallest, no choice came that close, and the
wedge was not kept. Extrude2 took the set without its slivers: 413387.100
against 413387.352 mm³ (0.25 mm³, the wedge over 72 mm, short), within
the volume tolerance. Extrude8 then found the wedge, the strip and the
triangle in its probe, cut them instead of the half ring (413387.057
against 413386.577 mm³, 46 faces against 41), and the error carried on to
the end.

A sliver smaller than a square of the import's tolerance on a side (1e-4
mm² at 0.01 mm) is now a speck: it takes no part in the choice and is
never kept. No area the change asks for tells it, and a point inside it
tells nothing of its material. The probed set comes with all its slivers,
then with the ones the area keeps (the wedge, no speck), then with none.
Test: `a_speck_among_the_slivers_leaves_the_choice_to_the_others`.

Expected next: Extrude2 as with mitcad#5944 alone (413387.334 mm³), and
Extrude8 the half ring, the strip and the triangle. In the run without
this change, the triangle's prism stayed from Extrude8 to the end (its
three faces still only in the replay after Chamfer2), and the main body
ended with 728 faces against 729. Without the prism it is to end with
about 725: the replay's own fewer faces listed above (the wall on `c99`,
the bore piece at x -49, the bevels at z 40, Chamfer2's cone) were hidden
by the prism's three. The row's `face difference` is 4 until those are
found.

## A read extrusion the kernel refuses, and one import per design (mitcad#6053)

Eight cli tests imported a design that another test imports too, each over
100 s in the bundle checks. The kept traces of bundle-dev-1207 told where the
time went.

**A definition read whole, refused by the geometry kernel.** The frame
design (`920a1cef`) took 90 of its 164 s in Extrude7 (item 36). Its first
definition has every input read from the file, and the boolean refuses it in
3.7 s ("the boolean operation produced an invalid shape": the outline of a
face crosses itself, mitcad#5157's bands). The import then tried nine
guesses of the same item, each 10 to 56 s, on the replay's body and again on
the file's state. None could be right: a guess replaces an input the file
does not tell, and here there is none. So where every input of an extrusion
is read and the kernel's boolean refuses the result, its guesses are not
tried (`read_extrusion_refused`, `core/import-replay/src/lib.rs`), and the
trace says so. The exact retry on the file's state still runs with the read
definition. An extrusion that builds but misses the file's bodies, one that
cuts nothing, and one with an inferred or unknown input keep their guesses.
Tests: `core/import/src/tests/read_extrusion_refused_6053_tests.rs`.

**The trace's cut.** The shell design (`cb878d35`) spent 110 of 206 s after
the replay. The comparison took 4.6 s of them; the rest was the import
trace's cut of the final wall by the stored one, whose limit of 4 s the
kernel's boolean does not heed. Only a traced import makes that cut.
`cli.f3d_rounded_shell_wall` leaves it out with
`MITCAD_IMPORT_ACCEPTED_DEVIATION` at the import's own 0.01 mm. The linked
document of the design took 66 s more: its suppressed roundings are
evaluated (mitcad#6069). Until those were fast (mitcad#6082) the test
imported the design without that document; since mitcad#6179 it imports the
design as reported (83 s in the first check with both changes).

**Where that cut runs on (mitcad#6179).** An operation that a cancel or a
limit was to stop, and that ran for a second or more, now gives its
`boolean-trace:` line in the import's trace too: each phase's time, the first
phase that ended with the cancel asked for, the steps of the kernel's
boolean by their time, and when the kernel last went on, answered the cancel
and came back. The trace's words for the body say how long its cuts took
where they had 4 s. `cli.f3d_rounded_shell_wall_cut` runs the cut on the two
walls the import wrote and prints each step as it is reached
(`MITCAD_BOOLEAN_TRACE=steps`).

**What it stood on (mitcad#6337).** One pair of faces of the two walls: the
same B-spline surface twice, its inner knots written once more in the stored
wall, with a side that is one point. A walk along the surfaces' section that
started at that point had made its step 2e-7 there, and the kernel never let it
grow again where two surfaces lie on each other: 5.1 million points across the
face, 9 s, and 53 s for the curve through them, with no question for the
cancel. OCCT port patch 6337 grows the step back as elsewhere along a walk and
lets the intersection of one pair of faces ask for the cancel. In the OCCT lab
the pair takes 0.1 s instead of 63 s and the kernel's cut 3 to 4 s each way.
The stored wall less the replay's was empty; the replay's less the stored one was
refused by the kernel when it built the result (mitcad#6396, below), which nobody
saw before since the cut never got there. In the first bundle check with the patch
the other cut, which leaves nothing, was stopped at its 4 s on a loaded
machine, and one operation given up still ran when the import ended 35 s later.
The kernel's own cut asks at least every 0.25 s in the OCCT lab, so a step of
ours after it is likely; the log does not say which. The look whether the cut
away body lay within the tool (`lies_within`) now asks for the cancel between
its steps and before each point, and traces them (`boolean-trace:
enclosed-in-tool`). `cli.f3d_rounded_shell_wall_cut` asks that each cut ends by
itself within its 4 s or is back within a second of them.

**A crash beside it (mitcad#6808).** Now and then the test's program crashed
in the kernel's edge/face intersection, on a worker thread: 0.23 s into the
first cut without port patch 6337 (bundle-dev-1248), and 1.3 and 1.6 s into
the second cut with it (bundle-dev-1272 and 1277). The program writes the
frames of the thread that crashed (`geometry/tests/crash_frames.hpp`) and the
test prints them; those of bundle-dev-1277 named the cause. The walls have
offset faces with a side that is one point, whose normal there comes from
surfaces kept in a list, and reading that list wrote the place read last into
it: the boolean's threads, which share the face's surface, spoilt it for each
other. OCCT port patch 6808 keeps them in arrays. The same race could give the
normal of another span with no crash.

**It crashed now and then (mitcad#6808).** In 2 of 34 runs of
`cli.f3d_rounded_shell_wall_cut` the process ended with signal 11 in the
boolean's edge/face step. The walls have faces on offsets of surfaces with a
pole, and the threads of that step looked the normal's helper surfaces up in
one shared list that changed as it was read (OCCT port patch 6808,
[its tests](../../../third_party/vcpkg-ports/docs/opencascade-patch-tests.md#6808)).
Where the kernel's signals are caught (`catch_occt_crashes`,
`geometry/src/guard.cpp`), the same fault leaves that edge and face out of the
boolean, with only a warning. `cli.f3d_rounded_shell_wall_cut_repeated` runs both
cuts up to the end of that step 20 times on all cores (mitcad#6607). In the OCCT
lab 16 of 60 such steps had a failed pair without the patch, most of them with
other distances from edge to face too, and none of 120 with it. A failed pair
crashes the program only now and then, so the test asks for none, and for the same
distances in every round. (The walls' edges cross no face of the other wall.)

**What the cut failed on then (mitcad#6396).** The kernel refused the replay's
wall less the stored one when it built the result. The section of two faces
ends inside an edge both walls have, one edge only within 0.0156 mm, and
splits it. The kernel shrank the vertex there to the section's 0.0001 mm, did
not find it on the other wall's edge 0.0085 mm away and took that edge's far
end instead: a piece of no length. OCCT port patch 6396 keeps the vertex at
the tolerance of the pieces it ends. Both cuts are done and leave nothing:
within their tolerances the walls are one. The test asks for both cuts done
and for valid pieces; a cut that was stopped at its 4 s is made once more with
30 s.

**The cut stops at its limit (mitcad#6181).** The geometry kernel's booleans
run on a thread of their own that a cancel or a passed deadline gives up
(`abandonable_boolean`, `core/ffi-kernel/src/kernel/abandon.rs`), so the trace's cut
returns after its 4 s whatever step the kernel is in and the import goes on;
the boolean given up runs beside it until it next asks, or until the process
ends. `cli.f3d_rounded_shell_wall` asks that the comparison of the final
bodies ends within a minute. Since mitcad#6589 its import does not make the
cut, as the two walls lie on each other
([The shell design's import in the bundle checks](f3d-performance.md#the-shell-designs-import-in-the-bundle-checks-mitcad6589)).

**The tests now.**

| Test | Now |
|---|---|
| `cli.f3d_frame_corner_roundings` | one import, its own checks and those of `cli.f3d_cleaned_stored_states` |
| `cli.f3d_rounded_shell_wall` | one import of the design as reported, with its document: every item's outcome, its own checks and those of `cli.f3d_rounded_shell_offsets` (mitcad#6179; `cli.f3d_rounded_shell_wall_whole` was the same import) |
| `cli.f3d_rounded_shell_wall_cut` | the import trace's cut of that import's final wall by the stored one, both ways: each ends by itself or answers the cancel of its 4 s within a second, its steps printed (mitcad#6179, mitcad#6337); both done with valid pieces (mitcad#6396) |
| `cli.f3d_rounded_shell_wall_cut_repeated` | that cut and the opposite one, 20 times on all cores up to the end of the edges' intersection with the faces: no crash, no failed pair, the same crossings and distances each time (mitcad#6607, port patch 6808) |
| `cli.f3d_relationship_contexts`, `cli.f3d_cusp_profile_rounding_chain`, `cli.f3d_pattern_fin_rounding` | the `check script:` of the rows `6de035fa`, `fc4f1709` and `db73863f` of `f3d.corpus_designs` |
| `cli.offset_across_seams_rib_state` | the stored bodies written without a replay (`MITCAD_IMPORT_DRESSUPS_STATES`) |

## The last faces of the report #1997 design (mitcad#6087)

Follow-up of the section above. No import was run. Read from the dumps
(`b8695c61.items`) and traces two bundle checks of row `b8695c61` kept.
Their trees did not yet hold mitcad#5975, so the triangle's prism is still
in them: 728 faces against the file's 729.

**The wall on `c99` is `c101`'s.** The section above took `c99` to be
1.3e-4 rad off `c96`. It is not: `c99` is in line with `c96` to 1.5e-12
rad, and joining their walls is right. The state's wall of 0.0146 mm² has
the normal (0.4926232, 0.8702427), which is `c101`'s; `c96`'s is
(0.4925074, 0.8703082). The line `c101` (7.02 mm) runs over the whole of
`c99` (0.0002 mm) within 2.7e-8 mm, though the two are 1.33e-4 rad apart.
The arrangement keeps a piece two curves share once, as the lower id's:
`c99`. Its wall then lay on `c96`'s plane and joined it.

Now a short whole line on a piece of a longer line gives way to it where
the short one, continued over the longer one's length, leaves it by more
than the sketch's resolution (1e-5 mm): a line that short says nothing of
the direction there. Lines that stay together over that length, as lines
drawn on each other do, keep the lower id. Tests:
`core/sketch/src/overlapping_lines_6087_tests.rs`.

The wall also splits Chamfer9's and Chamfer2's bevels at z 40 in the
state, so both follow from it.

**The bore piece at x -49 is Chamfer17's.** The kernel gives the bevel's
end vertices at y 30 a tolerance of 1e-4 mm where their edges need 1e-7.
The chamfer goes past the narrow face, and the walls taken away for it are
put back 9.17e-5 mm beside those vertices. The boolean made one vertex of
the wall's corner and the bevel's end. On the left the wall's foot ran
askew, from z 14.99991 at one end to 15 at the other, so Extrude8's cut
down to z 15 left no piece of the wall. On the right the strip between
bevel and wall came to a point.

Before the walls are put back, the vertices of the bevelled body that
reach across a gap of 1e-5 mm or more to an edge of a wall
(`vertices_reaching_across`) are now cut down to what their edges need, on
a copy. The gap is the narrowest strip an importer's chamfer keeps. Where
that gives no valid solid, the vertices stay as the kernel made them. Test:
`geometry.wall_put_back_beside_bevel`.

Extrude17's walls at x -49 (865 mm² in one against 745.9 and 119.2) and
the hairline faces at x 49, z 68 to 85, follow from the same two vertices.

**Chamfer2's cone.** The two pieces (42.87 and 8.34 mm²) lie on one
surface and share one edge curve, but their foot arcs end 1.16e-5 rad
(3.6e-4 mm) apart, at a vertex of tolerance 3.8e-4 mm. The kernel's face
merge took the next edge of the merged outline only where it starts within
a tenth of the group's shortest edge, here 3.9e-6 rad for an edge of 1.4e-4
mm. It now goes on to the one edge that starts within the vertex's own
tolerance (port patch 6087,
[its tests](../../../third_party/vcpkg-ports/docs/opencascade-patch-tests.md#6087)).

**Extrude8 cut the strip and the triangle alone.** Bundle-dev-1215's
trace is the first with the three fixes and mitcad#5975. Every item up to
Extrude2 has the file's faces (Extrude2 42, 413387.352 mm³ on both sides).
Extrude8 has 46 against 41 (413387.284 against 413386.577 mm³), and every
item after it has the same five more, up to 734 against 729 at the end.

The probe found the strip and the triangle on one side of the sketch and
the triangle alone on the other. mitcad#5975 puts the sets of the change's
area that hold such a short set before it. But the candidates are ranked
afterwards (`rank`) by how near their change comes to the state's, and a
probed set counted as making the state's own change whatever its size. So
the strip and the triangle came first again, though their prism is 0.069 of
the 0.775 mm³. Their faces lie within the tolerance of the file's, so they
were taken, and the half ring was left standing.

What the probe found now goes to the sets of the change's area that hold
it (`area_sets_before_short_probes`), here the half ring, the strip and the
triangle. The short sets are judged by their own prisms, which cannot make
the change, and are left out. Tests:
`a_probed_set_of_slivers_short_of_the_change_comes_after_its_area_sets` and
mitcad#5975's.

**Expected.** Extrude8 with 41 faces, and since the five faces are its
alone, Chamfer9 54, Chamfer15 62, Chamfer2 71 and the main body 729, the
file's. The row asks for `face difference: 0` and `replay matches: yes`;
the next bundle check shows it.

## A join that touches its body along an edge only (mitcad#6282)

An extrusion joins a ring (radii 16 and 19 mm, 2.9 mm high) to an adapter
that its outer circle meets along an arc: the two share an edge and no
face. The file keeps both in the one body the item names, and its state
adds the whole ring (956.615 mm³). MitCad's extrusion joins solids that
share a face or overlap, and makes a tool that does not a body of its own,
so the item fell back; the extrusion of the ring's end face after it then
found no profile.

Where a join names one body and its state adds the whole prism of its
profile, to 1e-4 of it, the definitions tried after the plain join now
hold the extrusion as a new body and a combine of the two that stays one
body (`one_body`, as the import writes every join of the file's bodies that
do not touch, mitcad#2986; `joined_at_an_edge` in `features.rs`). Profile,
extent, operation and body are the file's own, so the item's inputs count
as read, and the history's state checks the result as any other's.

**A suppressed rounding's edge that is gone** (mitcad#6282). The same
design's suppressed rounding names two rims of a bore. The decoder finds
one in the file's state right before the item, the other only ten states
earlier: an item between took it away, and the original application lists
the first alone. The import looked for both on its replay and brought no
definition in. Where the replay lacks an edge, the one edge a suppressed
item names from an earlier state is now left out as the edges the history
no longer has are (`without_earlier_edge`); the inputs are inferred.

**A profile of a face alone after an empty sketch** (mitcad#6282). An
extrusion of the same design takes a ring's face for its profile and names
no sketch. The import makes the face's definition first and then looks at
the last sketch before the item for regions, as a guess; that sketch has one
point, and its "its sketch has no profiles" ended the item with the face's
definition in hand. The face's definitions are now taken there, as where no
sketch comes before the item.

## Copies in other places than the file's (mitcad#6249)

A symmetric pattern with a wrong spacing keeps the file's volume, area,
centre of mass and face count: its copies move evenly to both sides of the
original. Such a pattern was reported as verified. For an item that makes
copies (a rectangular, circular or path pattern, a mirror;
`ops::makes_copies`), a result the other measures accept is therefore also
compared by its second moments of volume (`copies_check`,
`geometric.rs`; `Kernel::second_moments`): the change of the bodies' sums of
x², y², z², yz, xz and xy over their volume, against the change between the
file's two states. Where they differ by more than the volume may
(`history::CHANGE`), the changed faces are compared with the file's, and
where those do not lie on the file's either, the candidate is a deviation:
"its result has the file's volume and area, but its copies lie in other
places than the file's". Nothing is compared where the state keeps another
number of solids than the replay, or where a kernel or a state gives no
moments.

## A rounding that ends where the face beside it runs tangentially into another (mitcad#6249, mitcad#6518, mitcad#6647)

Item 10 of `5512a94c` rounds the ends of both legs under a tube with 1,
Tangent Chain off, 20 edges, all found by their names. It came in as the
stored body until mitcad#6518. The history's bodies before and after it show
what the file makes of them.

**Where it runs on.** The straight inner edge of the longer leg's top ends
where a rounding of 10 (item 8) rises from the leg to the tube's end. No
edge is named past that point, but the file rounds the next one too, the
curve between the tube's bore (radius 10.5) and the rounding of 10: the
material rises there, and a rounding carried straight on would run into it.
So 22 edges are rounded, not 20.

**Where it ends.** At the curve's upper end the rounding of 10 runs
tangentially into the plane of the tube's end, and the curve into the
bore's circle there. The file does not round that circle. Its rounding
stays the ball between the bore and the *cylinder* of the rounding of 10,
that cylinder continued past its face, where it lies outside the body, and
the plane of the tube's end cuts it off. It therefore thins out along the
circle and ends on it about 15 mm further on, at (9.262, 4.946), where the
ball's centre is as high as the plane: 11 from the cylinder's axis and 11.5
from the tube's. A rounding of the circle itself is another shape.

**What MitCad does.** The geometry kernel's chain takes the curve and fails
at its upper end ("cannot end the rounding at a vertex: the rounding's
contact does not reach the edge at the vertex"). Where the kernel's own
ends at the selected edges fail, `over_tangent_ends`
(`geometry/src/dressup.cpp`, `geometry/src/tangent_ends.hpp`) builds what
the file has, before a run-out over the next edge is tried: it runs on into
the edges that rise past a selected edge's end, fills the space between the
plane and the cylinder continued beside the edge, past where the rounding
thins out, rounds the edge through it at the full size and cuts the space
out again. The rounding of the curve is named after the selected edge.

**The rim after it.** Item 11, a rounding of 1 round the tube's outer rim
and the edges that go on from it, ends at both ends of the tube in the tube
of item 10's rounding of the leg's foot, a torus of 9 and 1: the ball's
centre circle, 14.5 round the tube's axis, touches that torus's, 9 round the
foot's (the axes are 23.5 apart). The ball comes to rest there, tangent to
the torus along its whole section. At z = +45 the geometry kernel built
that end; at z = -45, its mirror image, it failed ("the rounding's surface
and the face at the end do not intersect"): it walks the two in opposite
directions, and there it found one contact on the torus's edge, which that
contact only touches, instead of just short of it. The rim at z = -45 was
then built by the retry 0.1 % smaller, with 0.999 (`with_shrink_retry`,
`geometry/src/dressup.cpp`). Its last short piece ran from 0.999 to the
torus's 1, 0.00015 mm off its own torus, and could not be joined with the
others: 118 faces where the file has 116. Port patch 6647 ends such a
rounding at its end section either way, at the full 1 (mitcad#6647).

The exact and the walked pieces of the rim are joined where the walked ones
are put on the torus (`canonical_walked`, `geometry/src/canonical.cpp`). A
walked face of another ring, whose boundary moved 0.00004 mm where its fit
explains 0.00002, kept every walked face of the body from its surface; it
now stays as the kernel made it alone.

At the full radius the rim at z = -45 is two pieces, and the first check
that counted them found 117 faces: the walked one, 3.4 mm long, lies within
0.00001 mm of the torus, but its boundary moved 0.000059 mm where its fit
explains 0.000024. Its contact with the tube had been put on the circle
through three of its points, whose centre lay 0.00046 mm beside the tube's
axis, and as a line round the torus that circle is so far off at the
contact's end. A contact between two surfaces about one axis now goes on the
circle where they touch (`coaxial_circle`), and the two pieces are one face.

The rim at z = +45 stayed a B-spline for another reason (mitcad#7186): it
lies within 0.00001 mm of its torus and its boundary hardly moves, but the
converted body was refused, its volume gone from 51028.868586 to
51026.063568. The torus was right and the volume before was not. The check
integrated each face with one Gauss rule over each whole edge, and this
rim's contacts, 33 and 35 mm long, are splines of three knot spans, each run
through at another speed: the area beside the contact with the tube's end
came out 0.242 mm² off. The check now integrates span by span
(`analysis::closed_volume`); its limits are the same.

Tests: `geometry.fillet_past_tangent_end` (the tube, a leg and the rounding
of 10 alone), `geometry.port.6647` (the rim into the foot's rounding, both
ways round), `geometry.walked_face_refused_alone`,
`geometry.walked_face_short_contact` (a contact as short as this one),
`geometry.walked_face_uneven_contact` (a rounding with such contacts),
`cli.f3d_reported_symmetric_extent` (the design: 116 faces, the rim's
radius 1 and its torus at both ends).

## The faults found by reading the import (mitcad#6465)

Four faults found by reading the code, each with a synthetic test. No
import was run: how many inputs and items they change is what the corpus
rows of the next bundle check show.

**The last state of another document.** A reference to an entity of another
document (`resolve_external`) was looked for in that document's states from
the oldest on, though the rule is the last state first: `view(k)` rolls the
newest `k` states back, and the search began at the far end. An entity that
a later operation moved, its name kept, came in at the place it was made,
and the note counted the states from the wrong end. The search now starts
at `view(0)`, and a face or body found in an earlier state is taken as
`view(0)` has it. The states of a document are named once for all the
references into it (`States`), within the room one design has for all the
documents together. Test:
`references_into_another_document_take_its_last_state`.

**One rule for whose history a blob is.** The import and the decoder both
link a history blob to the component whose items name most of its
operations, but the import settles the blobs one after another
(`link_by_items`): a blob with its component, or a component with its blob,
is no rival of the others any more. The decoder judged each blob against
all the others at once. With one history of operations 1 to 3 and one of 1
and 2, and two components whose items name just those, the import linked
both and the decoder only the first, so the inputs of the second
component's suppressed items had no state to be looked for in.
`Timeline::links` now calls the import's rule, which moved to
`core/f3d-design/src/f3d_links.rs` with its tests (`mitcad_import::f3d_links`
still names it). More histories are searched for inputs than before; one the
items do not tell apart stays without a component, as the decoder does not
compare bodies. Test: `a_history_is_linked_once_the_one_before_it_is_settled`.

**An approximate match taken again.** A definition that matches its state
only approximately is undone while closer ones are tried, and built again
when none is closer. It was then judged by other rules than when it
matched: against the whole state, also where the history keeps bodies its
join had merged (`merged_by_join`), and without the rule for a difference
the bodies before it carried (`beyond_tolerance`), so such an item fell
back with its match in hand. The bodies its join merged were not left out
of the later states either. And where the import asks for valid bodies, an
invalid one that was there before the item refused it. Both places now ask
the same functions (`core/import-replay/src/judging.rs`: `match_state`,
`admit`, and `judge_built` for all at once). The trace says why a
definition built again is not taken ("built again is not taken for its
state"), and the item's note has that cause. Tests:
`an_approximate_join_taken_again_leaves_out_the_body_it_merged`,
`an_approximate_match_taken_again_does_not_answer_for_bodies_before_it`.

**Valid bodies on every way.** `Options::validate` (the `.ipt` and
`.sldprt` imports) refused a definition that makes an invalid body only
where the item's own state was known. An item without a state of its own,
a pattern taken with an extrusion's other profiles and an item whose state
holds pending items' bodies too were taken unasked: the report named the
body as not valid, but the item counted as parametric and the file's valid
body was not used. All three now ask, with the same note. An `.f3d` import
does not set the option and is not changed by this. Tests:
`an_item_without_a_state_does_not_take_an_invalid_body`,
`an_item_with_pending_bodies_does_not_take_an_invalid_body`,
`another_profile_that_makes_an_invalid_copy_is_not_taken`.

## Pieces of a split, a pattern's roundings: what the state tells (mitcad#6282)

A jig's frame is cut in three by a split; two of its pieces are cut and
pasted later, and one of them carries 1077 small rounded bosses.

**A cut and paste of a split's piece.** The replay keeps the split body's id
on the first piece in geometric order, the file on another. The body's record
tells the pieces apart (mitcad#4135), but the record of a body that a cut and
paste at or after the item moves is not trusted by itself, as it lies in
another component's blob at the end. The import then took the piece the
maker's index names, another one. Such a record is read now in one case: it
gives a piece of the split whose other piece the index names, and the two are
in one component or the record's piece is not in the one the body goes to
(`Importer::recorded_piece` in `core/import-replay/src/records.rs`). The
second half is needed where an item before has moved the index's piece into
the destination: in the design the two pieces went there one after the other,
and the second item copied the first one's piece again. Tests:
`both_pieces_of_a_split_are_cut_and_pasted_one_after_the_other`.

**The body cut in the states after the move.** The file's history keeps a
body cut into another component where it was cut from as well; the stored
design has it in the destination alone. Every later state then held a body
more than the replay, so the next item with a state of its own could not
match it. Where the item's state holds the same solid in both components and
the design does not keep the first, that one leaves the states from the
item's on (`Importer::retire_moved_cut` in
`core/import-replay/src/pasting.rs`).

**A pattern whose copies have their roundings.** A pattern of a feature with
its fillets has two definitions, without and with the fillets on the copies.
The one without comes first, as it is quick and often the file's. Where the
item's state shows the roundings, the one with them comes first
(`Importer::state_shows_dressups` in `core/import-replay/src/ops.rs`): the
faces the state adds are nearer to the copies times all the objects' faces
than to the copies times the faces without the roundings (4269 for 1077
copies of two faces and two roundings). Both are still tried and checked. The
counts must be read, the pattern not symmetric and no element left out. Test:
`a_state_with_rounded_copies_is_told_by_its_faces`.

**A failed boolean's reason.** With the import's trace on, a boolean the
kernel gives up on prints its report ("boolean-trace: the kernel's boolean
failed:", each error and warning with the box of its shapes).
A join refused because the kernel widened its result's edges prints its two
operands as BREP text ("boolean-trace: operand 1 of 2 ...", then
"boolean-trace: brep|"), where they have 100 faces at most together and for the
first two such joins of a run, so that it can be repeated in OCCT alone. A
diagnosed design's test prints these lines whole, past its limit of 250 lines
an item.

**A point beside its own face.** The geometric check measures up to 16 points
of each new face against the file's faces. A point is taken where the kernel
says it lies inside the face's outline, told by polygons of the edges, and that
can be wrong: on a bore's cylinder that runs on into an elbow a point lay
0.25 mm past the line where the two meet, 0.0104 mm from the elbow. It refused
a join that agreed with the file in every other point. The points chosen are
now told by the edges' curves too (`inside_the_curves` in
`geometry/src/query.cpp`), and one outside is left out; with the trace on it is
counted ("geometry: 1 of 16 points of a face lie outside it by its edges'
curves"). Measuring the point against its own body does not find it:
`boundary_distances` tells a point on a face's surface by the same polygons.
Test: `geometry.query` (`test_new_face_points_lie_on_it`).

## Fillet44 of ranks 158 and 161 builds (0.97.0)

Fillet44 (item 191) of `de7b8b9d` and `a9e82a9a` was one of the design's two
fallbacks. In the release gate of 0.97.0-rc1 and in the checks of
bundle-dev-1298, 1301 and 1302 it is parametric and verified in both
versions, so the design is at 191 of 199 items: 1 fallback (Fillet34, item
137, by the owner's decision in mitcad#5061) and 7 skipped. The tests
`cli.f3d_floor_loop_design_whole.<content id>` still expected 190 and 2, and
failed on the better result.

From the kept traces of the earlier version, bundle-dev-1290 against the gate:

| | bundle-dev-1290 | 0.97.0-rc1 |
|---|---|---|
| Fillet34 (137), its own result | 4805.95 of 4914.79 mm³, falls back | the same |
| Fillet44 (191), definition 1 | fails after 24.5 s | builds in 2.2 s |
| Fillet44 against the file's state 492 | stored body taken | volumes, areas and centres within 9.0e-6 of their size; its body has 220 faces, as the file's |
| The rounded body at the end, off the file's | 0.0010 mm | 0.0010 mm |
| Fillet44, the whole item | 55.1 s | 2.3 s |

So a fillet of the item's two edges on the state before it does give the
file's state. Two sections above say it cannot, as the file's state also
runs Fillet34's cylinders 0.134 and 0.006 mm on into the start wall. Those are
the rounding's own ends: port patch 0990 grows the neighbouring rounding up to
the cut by the same 0.135 and 0.0056 mm (`f3d-rounds-4.md`, round 18).

Which change brought it was not singled out. The runs of the whole imports
rule out port patches 6216, 6219 and 6282, each of which was in a bundle where
Fillet44 still fell back, and 6337 and 6808, which bundle-dev-1298 did not
have. Of the fillet changes that remain (port patches 6270, 6419, 6450 and
6582, and mitcad#6804's shared search), 6419 fits best by its text: a start of
the walk that is no section of the ball is refused, and the next place or the
neighbouring face is tried.

The test now asks for Fillet44 parametric and verified with its inputs read.
