# MitCad document API

The application and `mitcad-cli` drive a document only through JSON:
`Document::command`, `query`, `preview`, `run_script` and `report`
(`core/model-api/src/lib.rs`, exposed to C++ by `core/ffi/src/lib.rs`).
Geometry comes back as `Shape` handles (`body_shape`, `profile_shape`,
`preview_body_shape`, `preview_tool_shape`), so a new command needs no
change to the C++ bridge. A rejected command or query raises an error
(`rust::Error` in C++) with a message for the user and leaves the document
unchanged. The model's design (recompute, caches, file format, threads) is
in [docs/architecture.md](../../../../docs/architecture.md).

The reference is one file per topic ([the topic files](README.md)), read
in the order that list gives. This file is the first: identities and
names, values and units, references to geometry, the rules every feature
definition shares, the timeline commands and the general queries,
previews, scripts, errors and notices and the design policy, and for the
developers the classes of commands and queries, how to add to the API,
progress and cancellation, recompute workers and caches. Every command,
query and feature type has one main entry, in the file of its topic: a
command's or query's row in a table whose first header cell is `Command`
or `Query`, a feature type's section under `Feature definitions`. Other
places link to it.

## Identities and names

| What | Form | Notes |
|---|---|---|
| feature | `"F7"` | assigned when created and saved in the design file; its timeline position is separate |
| body | `"F7.b0"` | the creating feature and a number; its display name (`Body1`) is separate and can be renamed |
| component, occurrence | `"C2"`, `"O3"` | `C0` is the root component; names `Plate` and `Plate:2` are separate (see [Components and occurrences](assemblies.md#components-and-occurrences)) |
| sketch point, curve | `"p4"`, `"c3"` | one id space per sketch; `sketch.add_rectangle` makes lines `c<k>`..`c<k+3>` (line i from corner i to i + 1, corners counter-clockwise from the anchor) and then their corner points, a circle a curve and its centre |
| sketch constraint, dimension | `"k2"` | one id space per sketch |
| sketch text | `"t5"` | numbered with the points and curves |
| glyph contour of a text | `"t5.g2.c1"` | contour 1 of character 2 (spaces and line breaks counted) of text t5; usable wherever a curve id can stand in a name (`r{t5.g2.c0}`, `F3:side(t5.g2.c0)#1`, `#k` numbering the contour's pieces) |
| profile region | `"r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"` | the sorted segments of its outer boundary; a circle alone is `"r{c5}"`; an end where several curves meet is `c2+c5`, a free end `-` |
| face | `"F3:side(c1[c4,c2])"`, `"F3:end(r{…})#1"` | named by the feature that made it; each feature type lists its face names below; `#k` numbers the pieces of a split face |
| edge | `"E{<face>\|<face>}"` | the two faces that meet there, sorted by text; `#k` when several edges lie between the same faces |
| vertex | `"V{<face>\|<face>\|…}"` | the faces that meet there, sorted |

The grammar is in `core/model-base/src/topo.rs`. A reference without `#k`
means every piece: `"E{F2:end(…)|F2:side(c1[c4,c2])}"` rounds both halves
of an edge a cut divided. A segment `c3[c2,c4]` is the piece of curve c3
between the curves c2 and c4, in the curve's own direction.

### Names after a sketch change

A side face is named by its segment, so a sketch edit that gives the
segment another neighbour renames the face although it is the same face:
deleting the arc `c72` at a corner and adding the circle `c103` there
turns `F31:side(c71[c104,c72])` into `F31:side(c71[c104,c103])`. Features
find such faces, edges and vertices again
(`core/model/src/features/renamed.rs`), wherever they resolve a name on a
body: fillet and chamfer edges, faces and reference faces, the faces of
shell, draft, offset, delete, replace and split face, tools and targets
on faces, extents to faces, sketch planes and projections, hole
placements, threads, loft sections, sweep guide surfaces and paths of
edges, patterns of faces, construction geometry, alignments, joints and
assembly constraints:

1. A name that finds what it names is used as it is.
2. A face name that finds no face finds the faces of the same feature and
   role whose key has the most curves in common with it: a side face's
   segment must have the same own curve (then the most end curves, those
   at the same end first), a region key the most shared curves; names in
   keys (a fillet's edge, a shell's face) compare the same way. A
   reference takes the best match only when it is the only one (the
   pieces `#k` of one face count once); a tie fails with the candidates:
   `F31:side(c71[c104,c72]) is ambiguous after a sketch change:
   F31:side(c71[c103,c72]), F31:side(c71[c104,c103])`. The error speaks
   of a sketch change only where no candidate has the sketch keys (the
   segments and regions) of the reference; a tie of names that differ
   otherwise, such as in the piece of a modelled thread a chamfer was made
   on, reads `… is ambiguous after an earlier change: …`.
3. An edge name `E{A|B}` that finds no edge finds A and B each by rule 2
   and takes the edges between the faces found: one with `#k`, all
   without. Of tied faces only those that meet the other face count;
   several edges so found fail as a tie does, except where geometry
   settles the tie: a joint origin reads only a circular
   edge's centre and axis, so several arcs of one and the same circle (a
   ring's circle that a shortened face's end cuts in two where its long
   edge cut it once) give it one frame, and the first is taken, without a
   warning (the joint means the same circle). Arcs of different circles
   and straight pieces fail with the candidates. A feature's edge (a
   fillet's, a chamfer's, a path's) whose name found its edge in an
   earlier evaluation is settled by where that edge was: the candidate
   whose middle is nearest to it is taken, with the warning of a renamed
   edge ([Tied edges and where they were](#tied-edges-and-where-they-were));
   candidates equally near fail with the candidates.
4. A vertex finds each of its faces by rule 2.
5. A name with nothing like it fails (`the body has no face …`).

A hole that an ordinary feature (an Extrude cut, a Combine) cut into a sheet
has two names: the cut's own wall, `F5:side(c1)`, and, once a later sheet
feature built the sheet again, the sheet's, `F3:sheet_side0(F5:sheet_curve(0))`.
Before rule 2 a face name by either finds the wall by the other, as the sheet
records them (`cut_walls` of
[`sheet_state`](sheet-metal.md#sheet_state)), also for an edge or a vertex of
it and in a key; the feature does not warn, as nobody changed the hole. So a
projection, a joint origin or a fillet on the hole holds when a Sheet Cut is
put before it, suppressed or deleted. On a mirrored or patterned copy of the
sheet the two names are the copy's, `F6:inst1(F5:side(c1))`, and the sheet's;
where a join makes one sheet of the two, the copy's name finds the copy's wall
only, never the original's. A hole that is gone stays gone, and a
name that several walls of the sheet carry fails with the candidates (`a
reference is ambiguous after the sheet was built again: it could be any of 2
walls`). The same holds for a cut across a bend, in the bend and in the panels
beside it, where its wall is square to the sheet. Such a wall is one face as the
cut leaves it, and one in each panel and bend it runs through once the sheet is
built again: an edge or a vertex of it finds the one that meets its other faces,
the whole wall as a face is then any of several walls (the error above), and a
face reference to one of them finds the cut's whole wall when the sheet feature
goes, with the warning `… after an earlier change joined its pieces`. A wall
that leans in the bend, which `sheet_walls` `square` makes square there, is
another wall and has no record: rule 5 (`core/model/src/features/cut_walls.rs`,
`core/model/src/sheet/rederive_bend_walls.rs`).

A join makes one face of those of its bodies that lie in one surface, and one
edge of their edges along it. A name from before that (a design saved while
the kernel could not merge the faces, or whose bodies touch only since) that
finds nothing now, or an edge name without `#k` that finds several edges, means
what it meant in the bodies before the join, where that was exactly one place:

- The same edge, face or vertex as then is taken, with the warning `… after an
  earlier change joined its pieces`.
- An edge or face that is only a part of a longer edge or a larger face now is
  taken where the feature lists every part of it, where a fillet or chamfer has
  Tangent Chain on, and by a reference that reads only its plane, surface, line
  or circle (a sketch plane, an extent to a face, an axis, a joint origin on a
  circle).
- Any other reference to such a part fails: `the body has no edge E{…} of its
  own any more: an earlier join made it one of the 3 parts of edge E{…}; pick it
  again`. The whole edge would take more than was picked.

A modelled thread's pieces are renumbered when the thread gets more or
fewer turns ([A modelled thread's end
pieces](holes-machine-elements.md#a-modelled-threads-end-pieces)). For their names:

- An edge name between a piece of a thread (`<f>:thread(<face>)#n`,
  `<f>:low_thread(<face>)#k`, `<f>:high_thread(<face>)#k`) and another
  face that finds no edge, also where the piece still exists elsewhere on
  the thread, finds the edge with the same `#k` between a piece of the
  same thread and that face (the other face by rules 1 and 2). Where
  both ends of the thread meet that face, the end the name means counts:
  a name from an end means that end; a number along the thread the end
  whose end piece's number lies nearer to it (the count changes by
  less than the thread is long); a number below half the pieces' count
  (an older numbering of the pieces) tells no end. Of several pieces at that
  end, the one nearest the end. A name counted from one end never finds
  the other end; when nothing tells the end, or the edges found are
  several, the name is not found (with suggestions, below).
- A face name in a key (a chamfer's or a fillet's face of such an edge,
  `F4:chamfer(E{…|F3:thread(…)#22}#0)`) takes another piece of the same
  thread as like it (rule 2), least alike, and a key's edge `#0` as like
  the same edge without a number (one edge where there were two), less
  alike than the same number.
- A face name of a piece that is gone finds the thread's piece only
  when the thread has one: a face alone says nothing of its neighbours.

The feature warns as for a sketch change (`edge E{…#22…} found as
E{…high_thread(…)#0…} after a change in Thread1`), and Auto Fix writes
the new name into the definition.

The feature keeps the name it was given (undo and the comparison of
versions see no change) and succeeds with a warning (`timeline` status
`warning`, the feature's `warnings`), shown in the timeline and the
browser as other warnings: `edge E{…c72…} found as E{…c103…} after a
change in Sketch10` (the sketch of the profiles of the feature that made
the face). Its notice says it in plain words, "an edge found again after
a change in Sketch10" (one notice for several edges: "2 edges found
again …"), the names its places ([Notices](#notices)).
Profile regions and face appearances follow the same rule
([Profile references after a sketch change](sketch-projections.md#profile-references-after-a-sketch-change),
[Appearances of faces](app-and-agents.md#appearances-of-faces)).

Two warnings name no sketch, as only that the pieces of a split face
changed is known, not which earlier change did it (a cut moved or deleted,
a larger shaft, a sketch edit):

- a plane, axis, joint or other reference to a piece (`…#k`) of a face
  that is whole again takes the whole face: `face F2:side(…)#0 found as
  F2:side(…) after an earlier change joined its pieces`; in plain words
  "a face found again after an earlier change joined its pieces";
- an edge name between a piece of a split face and another face that meet
  no more takes the edge between another piece of the same split and that
  face, where there is exactly one: `edge E{…#0|…} found as E{…#1|…} after
  an earlier change renumbered the pieces of its face`; in plain words "an
  edge found again after an earlier change renumbered the pieces of its
  face".

Auto Fix writes the names found, and several equal ones are one notice
("2 edges found again after an earlier change renumbered the pieces of
their faces"), as for a sketch change.

### A sketch's split or joined face

A sketch on a planar face follows its face when an earlier feature
changes (`sketch_face` in
`core/model/src/features/sketch.rs`): it lies on the face as the face is
now, at every evaluation. Where an edit splits the face into pieces that
no longer lie in one plane (a draft made symmetric about a plane across
the face: its two pieces lean away from the plane), the name means
several planes; the sketch then lies on the largest planar piece, the
piece most of the face is on, and warns `face F2:side(…) is split into 2
pieces that do not lie in one plane; the sketch lies on the largest,
F2:side(…)#1 (Redefine Sketch Plane puts it on another)`. Where a sketch
on a piece (`…#k`) finds its face whole (the draft one-sided
again), the sketch lies on the whole face and warns `face F2:side(…)#0
is no longer split; the sketch lies on the whole face F2:side(…)`. Pieces
that lie in one plane (a face a cut divided) are one plane: the sketch
lies on it, with no warning. The stored name stays as it is;
Redefine Sketch Plane stores another. 3D sketches on a face take their
plane the same way.

### A face sketch on a tilted face

A sketch on a planar face keeps its place and in-plane orientation on
the face when an earlier edit tilts the face (code:
`frame_to_keep` in `core/model/src/document/sketch_plane.rs`,
`DatumPlane::carry` in `core/model-base/src/datum.rs`). Every planar
face's default frame takes its x axis from the model X axis projected
onto the face (+Y for a face facing ±X) and its origin from the design
origin's foot on the face, so a face facing nearly ±X whose tilt changes
side (a Draft's pull direction flipped, its angle's sign changed) would
turn the frame half a turn, and a sketch's curves would land elsewhere,
even off the face.

So when an edit places a sketch on a planar face (`sketch.create`,
Redefine Sketch Plane onto another face, a sketch added or pasted with a
face plane), the edit's recompute finds the frame by the default rule and
the plane stores it in the same undo step: `"plane": {"face": …, "body":
…, "placed": {"origin": [..], "x_axis": [..], "y_axis": [..]}}`, in the
sketch's component's coordinates (for another component's face, after
the move into them). At every later evaluation the placed frame is
carried onto the face as it is then, the way the face moved:

- tilted (the planes meet in a line, a draft's hinge): turned about that
  line by the angle between the two normals, so the sketch's curves go
  where the tilt takes the face, on the same side of it for a tilt of
  either sign;
- moved along its normal (parallel planes, an extrusion made longer):
  moved along the normal, the same frame the default rule gives;
- as it was placed: the placed frame itself.

Nothing moves when the sketch is placed (the placed frame is the frame
it has). A face turned over (its normal opposite to the placed one's),
which no tilt does, gets the default frame. A move of the face within its
own plane is not seen (the plane is the same) and moves the sketch no
more than the default rule does.

- A face sketch stored without `placed` (a design file written before
  frames were stored) keeps the default rule, opening and later edits
  included, so nothing moves in it. Redefine Sketch Plane onto another
  face stores one.
- Redefine Sketch Plane with the same face (`placed` given or not) is the
  same plane: the own frame and the placed frame stay. An edit whose
  definition leaves `placed` out on the same face keeps the stored one.
- Reorient Design turns the placed frame with the design, also of a
  sketch on another component's face: seen in the sketch's coordinates,
  that face turns with the design too.
- A 3D sketch on a planar face keeps its frame the same way: [Support,
  frame and values of a 3D
  sketch](sketch-3d.md#support-frame-and-values-of-a-3d-sketch).
- A client may give `placed` itself (`sketch.create`, Redefine Sketch
  Plane): the frame is then carried from it from the start. A developed
  plane takes none, and a frame whose axes lie along each other is
  refused.

### Suggestions for a missing edge

An edge name that finds no edge by these rules fails.
Its error (`the body has no edge E{…}`, `edge E{…} no longer exists after
Chamfer1`, `edge E{…} does not exist because Fillet1 failed`) is followed
by at most five existing edges of the body that share one of the name's
faces as rules 1 and 2 find them, each with the face it has in place of
the name's other face, and how many more there are:

```text
edge E{F2:end(r{…})|F2:side(c1[c4,c2])} no longer exists after Chamfer1;
existing edges of body F2.b0 that share a face with it (suggestions only,
not applied): E{F2:end(r{…})|F3:chamfer(E{…})} (F3:chamfer(E{…}) instead
of F2:side(c1[c4,c2])), E{F2:side(c1[c4,c2])|F3:chamfer(E{…})}
(F3:chamfer(E{…}) instead of F2:end(r{…})), … and 3 more
```

- They are suggestions only: the feature fails, its stored reference is
  not changed and no feature takes a suggested edge. Pick one and edit
  the feature. A name found again by rule 3 (one edge) is used with its
  warning, and a tie fails with its candidates, as above.
- Best first: edges between the same two faces (another `#k`), then, for
  a missing piece of a modelled thread, the edges between another piece
  of that thread and the name's other face (the thread's
  pieces renumbered, before the edges that keep the piece number), then
  edges whose other face was made on the name's other face (a chamfer or
  fillet of the edge, an offset of the face), then edges whose other face
  is like it by rule 2, then the rest; each group in text order.
- None when neither face of the name is found (a face found only as a
  tie counts as not found), when the faces found have no edges, or when
  the geometry kernel cannot list edges.
- The lookup reads the body's edge list once, reads only the names that
  hold a found face, and keeps only the best five: a large body's edges
  never fill the message.
- The `tangent_chains` query's error for an edge the body lacks lists
  them the same way.

### An edge whose faces no longer meet

An edge name that finds no edge
([suggestions](#suggestions-for-a-missing-edge)) is refused
with what tells why. Before the general refusal, one more case is told
apart: the feature found the edge in an earlier recompute, and both its
faces are on the body (by their names, or found again by them) but
no edge runs between them, as when a sketch change puts a round
between the two side faces or a parameter change moves one face off the
other. The feature then fails with

- the person's message `an edge is gone: the two faces it ran between no
  longer meet`, its places the edge and the two faces as the body has
  them (painted while the pointer is over the message);
- the agents' detail `edge E{…} is gone: its faces F… and F… are on the
  body but no longer meet`, followed by the suggestions. Auto
  Fix counts it as a reference that is gone.

The refusals that say more come first: `edge E{…} no longer
exists after Chamfer1` (the timeline had the edge and an earlier feature
took it away) and `edge E{…} does not exist because Fillet1 failed`. An
edge between faces that never met (a name that was never an edge, such as
one between a block's front and back) keeps `the body has no such edge` /
`the body has no edge E{…}`: the feature never found it.

What the feature found is kept for the session: each evaluation records
the edges it found by their names (`Output::found_edges`), and the
document's result cache gathers them per feature (`Cache::found_edges`):
no memory budget drops them, Recompute All and forks keep them, a result
read from the result store adds none (a stored failure keeps its words).
A design opened afresh whose edge is already gone on its first recompute
gives the general refusal.

Code: `EvalContext::missing_edge`, `faces_apart`
(`core/model/src/features/mod.rs`), `EvalContext::edge_on`
(`core/model/src/features/renamed.rs`), `Cache::note_found_edges`
(`core/model/src/recompute.rs`). Tests: `core.model-tests`
(`an_edge_whose_faces_no_longer_meet_is_refused_as_gone`,
`an_edge_between_faces_that_never_met_keeps_the_general_refusal`,
`core/model-tests/features-patterns/src/edge_faces_apart_3673_tests.rs`).

### Tied edges and where they were

A sketch change can leave an edge's name as
like two edges as each other: a ring's circle that a shortened face's
end cuts into two arcs, where the face's long edge cut it once
(rule 3 of [Names after a sketch
change](#names-after-a-sketch-change)).

- **A joint origin** reads only a circular edge's centre and axis. Arcs
  of one and the same circle give it the circle it meant, so the joint
  takes the first arc without a warning: nothing changed for it and there
  is nothing for Auto Fix to write. A renamed arc found alone keeps the
  warning of a renamed edge, as every renamed reference does.
- **A feature's edge** (a fillet's, a chamfer's, a path's: every
  reference a feature resolves through `EvalContext::edge_on`) needs the
  edge itself. Each time its name finds its one edge, the feature keeps
  where the edge's middle is (half way along a line or an arc; the
  kernel's middle of another curve), for names a sketch change may rename
  (a face of the edge, or a name in its key, is named by sketch curves).
  When the name later ties, the candidate whose middle is nearest to that
  place is taken, with the warning `edge E{…} found as E{…} after a change
  in Sketch1`, which Auto Fix writes in as it writes any renamed edge.
  Candidates whose middles are equally near (within 1e-6 mm), or a
  candidate the kernel cannot measure, keep the question: `a reference is
  ambiguous after a sketch change: it could be any of 2 candidates`
  (`after an earlier change` where no sketch key changed, rule 2).

The places live with the result cache (`Cache::edge_places`, as the edges
a feature found do ([An edge whose faces no longer
meet](#an-edge-whose-faces-no-longer-meet)): no memory budget drops them, Recompute
All and forks keep them, a result read from the result store brings its
own). The design file keeps them in a top-level `edge_places` object, by
feature and edge name (`{"F3": {"E{…|…}": [x, y, z]}}`, millimetres in
the component's coordinates), only where the feature needs them: for an
edge its definition still names whose name the last recompute found
under another name or as a tie it could not settle. A feature not
evaluated now (suppressed, rolled back, opened and not yet computed)
keeps the places its last evaluation needed, or that its file kept
(`Document::needed_edge_places`), so that a save at another marker
writes the same places. Places of names
that find their edges stay out of the file, so that a design saves the
same whether or not it was computed before. So a design saved while its
names find their edges, opened afresh, meets a later tie as a
question until its names have found their edges once in that session; a
design file without `edge_places` has no places at all. A place is written only
by an evaluation whose name found its edge and read only by one whose name
did not, so it is not one of the evaluation's reads.

Code: `find_edge_near`, `edge_middle`, `may_be_renamed`,
`edge_of_circle_for`, `EvalContext::edge_on`
(`core/model/src/features/renamed.rs`), `Cache::note_edge_places`
(`core/model/src/recompute.rs`), `Document::edge_places_to_save`
(`core/model/src/document.rs`), the file's `edge_places`
(`core/model/src/file/v2.rs`). Tests: `core.model-tests`
(`core/model-tests/sketch-refs/src/tied_arc_fillet_4547_tests.rs`: a
fillet on tied arcs keeps the nearer arc, also reopened, and asks when the
file has no places or the arcs are equally near; `core.model.files`'s
`documented_example_loads_and_recomputes`: a design built and one opened
save alike;
`circle_tie_and_pieces_4490_tests.rs`: the joint on arcs of one circle
says nothing, one renamed arc alone keeps the notice), and
`core.shorter_profile_reported` (the reporter's design at the shorter
length: Joint4 computes with no warning before any Auto Fix).

## Values

Every length or angle of a definition is a parameter. In commands a value
is a parameter name (`"d3"`), a number in millimetres or radians, or an
expression (`"d1 / 2 + 5 mm"`, `"30 deg"`; syntax and unit rules in
`core/expr/src/lib.rs`).

- A number or an expression creates a dimension parameter owned by the
  feature (the next free `d<n>`, with a comment like `Extrude1
  distance`). Editing a feature with a number or an expression in a slot
  whose parameter the feature owns changes that parameter instead.
- An expression in a length slot reads its bare numbers in the document's
  length unit, as `evaluate` reads them: in a design in
  inches `"0.875"` is 22.225 mm, for a new parameter and for the slot's own
  one alike. A slot's own length parameter made in another length unit
  (while the document had another one) takes the document's unit
  with a new expression, so `"0.25 * 2"` typed into a dimension made in
  millimetres is 12.7 mm, not 0.5 mm; a number keeps its unit, and a
  parameter a slot names by name is never changed. JSON numbers stay
  millimetres in every design: a client that takes lengths in the
  design's unit converts them, or writes them as texts (`"0.875"`,
  `"0.875 in"`); positions (`corner`, `center`, `at`) take numbers only.
  Tests: `inch_entry_tests` (core/model-tests/api).
- New dimension parameters show lengths in the document's length unit
  (`set_units`) and angles in degrees. A slot whose name ends in `angle`
  (`size.angle`, `extent.angle`, `dimensions[k3].angle`) is an angle, and
  so are a groove weld's `bevel1` and `bevel2`; every other slot is a
  length unless it is one of the unitless slots below.
  A slot refuses a parameter of another kind; a unitless parameter's
  number is used as it is.
- **Unitless slots** (counts, factors, fractions): a number or
  an expression there makes a unitless parameter (`3`, never `3 mm`), in
  every document unit:
  - counts: a pattern's `quantity` (rectangular `direction1.quantity`,
    `direction2.quantity` and `direction3.quantity`, circular (and its
    `axis2.quantity`), path and
    scale patterns), a
    pattern's or mirror's `scale_groups` and `scale_copies` and
    `scales[i].groups` and `scales[i].copies`, a gear's `teeth` and
    `mate_teeth`, a pulley's `teeth` and `set_screws.count`, a printable
    bearing's `element_count`, a boss's `ribs`;
  - factors: a pattern's or mirror's `scale` and `scales[i].scale`, a
    scale's `scale.factor`, `scale.x`, `scale.y` and `scale.z`, a
    sweep's `end_scale`, a motion link's `coupling.ratio`, a gear's
    `profile_shift`, a sheet's `allowance.k`;
  - fractions, ratios and weights: a construction plane's or point's
    position along a path without `physical` (`definition.fraction`; with
    `physical` it is the length `definition.distance`), `extent.fraction`
    and every other slot whose name starts with `fraction`, a helix's
    `revolutions`, slots ending in `weight` (`tangency_weight`).

  An expression there that gives a length or an angle is refused with
  what to write instead: `d1 / 3` gives "the result is a length (5 mm);
  for a count write `d1 / 3 mm`". A count that is not a whole number is an
  error, never rounded, and says to use `floor(…)` or `round(…)`.
  A design file may hold such a slot's parameter in a length unit (written
  when the slot read its value in millimetres as its number). On load, a slot's own
  parameter that only unitless slots of its feature use, that no other
  parameter refers to and that no configuration sets becomes unitless with
  that number (its expression stays when it gives the same number without
  a unit, else the number replaces it, with a load warning when the
  expression named parameters). Any other parameter there (a user
  parameter in a length unit) keeps its unit with a load warning; the slot
  reads its value in millimetres as its number and keeps it on edits until
  it is changed.
- Parameters a feature owns are deleted with it, unless another feature
  or parameter, or a drawing (a drawing sketch's dimension or a
  dimensional constraint), uses them (they then become user parameters).
- Decimal point or comma: `"1,5 mm"` is `"1.5 mm"`. A comma directly
  between two digits is a decimal comma (also `,5` and `5,`); any other
  comma separates function arguments (`max(a, b)`, `max(1, 5)`), and `;`
  always does. `max(1,5)` is therefore `max(1.5)`, and its error says to
  write `max(1; 5)`. No thousands separators: `1,000` is 1 and `1 000` an
  error. Parameters keep their expressions with decimal points, in the
  design file and in the `parameters` query.
- Inch and foot marks: a `"` (or `''`) right after a
  number, spaces allowed between, is `in`, and a `'` is `ft`: `".875\""`
  is 22.225 mm in any design, `"3' 6\""` is 42 in (feet and inches add
  up). Only a number takes a mark; elsewhere a quote starts a text.
  Expressions are kept as typed.
- `name = expression` in a slot (`"width = 40"`, `"width = d1 * 2"`)
  names the slot's parameter as it sets it, in the same command and undo
  step: the parameter the feature owns there (or the one the
  slot uses, when it already has that name) is renamed and takes the
  expression; without one, a new dimension parameter of that name is
  made. A name another parameter has, or an invalid name, rejects the
  command; for an invalid one the refusal says why (`Pattern Extent is not
  a parameter name: a name has no spaces, use letters, digits and _`, `mm
  is a unit, not a parameter name`), as in `add_parameter` and
  `rename_parameter`. A single `=` after a word is this form; expressions compare
  with `==`. Renames by any command keep configurations, bindings,
  explode views, the parameters that
  [saved Positions](assemblies.md#positions-of-an-assembly) set and the
  [comments](app-and-agents.md#comments) on a parameter in step.
- **Removing a name**: `remove_parameter_name` gives a
  parameter a dimension or a feature owns (or a driven dimension's
  reference) its automatic name back, the next free `d<n>` as a new
  dimension parameter would get (`d1` again when nothing took it
  meanwhile). It is a rename: the expressions and limits that use the
  name are rewritten (the result's `rewritten` lists them),
  configurations, bindings and comments follow, features keep the
  parameter (they refer to it by id), all in one undo step (`Remove Name
  width`), and it is refused for what a rename refuses. A name that is
  automatic already (`d3`) stays, with no undo step; a user parameter
  has no automatic name and is refused (`gap is a user parameter: …`).
  The sketch's dimension editor runs it when the `name = ` before the
  value is deleted (`app/COMMANDS.md`). Tests: `remove_name_tests`
  (core/model-tests/sketch-refs).
- **A sketch dimension's value that uses the dimension's own parameter**,
  by its name or through other parameters
  (`BuckleDiameter * 2` in the dimension of `BuckleDiameter`), keeps
  that parameter, with its name, expression and value, as a user
  parameter, and the dimension takes the value as a new parameter of its
  own (the next free `d<n>`; `Slot = BuckleDiameter * 2` names it `Slot`),
  in the same `sketch.set_dimension` and undo step. Every expression,
  configuration and comment that names the parameter keeps it. The bare
  name (`BuckleDiameter`) only moves the parameter to the user parameters
  and makes the dimension use it, at the same value. The result's
  `user_parameters` lists what moved (`name`, `dimension`, and the
  `parameter` the dimension uses now) and its `notes` say it
  (`BuckleDiameter is now a user parameter (5 mm); dimension k3 is d7 =
  BuckleDiameter * 2`), and its `note_messages` in plain words for a
  person (`…; the dimension is d7 = BuckleDiameter * 2`: a
  sketch command's `warnings` and `notes` are the agents', with ids, and
  `warning_messages` and `note_messages` beside them what the application
  shows). A parameter that another dimension of the sketch
  uses as well stays the sketch's: the dimension only gets a parameter of
  its own. `BuckleDiameter = BuckleDiameter * 2` (the own name on the
  left) names and sets the own parameter, so it is refused as a
  circular reference, as any parameter's own name in its own expression
  is (`set_parameter`). A 3D sketch's dimensions follow the same rule in
  `sketch3d.set_dimension`, with the same result fields.
- **A feature value that uses the slot's own parameter**
  follows the same rule in `edit_feature`: `depth * 2` in the distance of
  an extrusion whose distance is `depth` (its own parameter) keeps `depth`,
  with its name, expression and value, as a user parameter, and the
  distance takes the value as a new parameter of the extrusion (the next
  free `d<n>`; `height = depth * 2` names it `height`), in the same command
  and undo step. Unlike a sketch dimension's, the bare own name (`depth`)
  leaves the slot as it is: definitions read back from the model (the
  `feature` query's `def`) name their own parameters so. A parameter
  another slot of the feature or another feature uses as well stays the
  feature's: the slot only gets a parameter of its own. The result's
  `user_parameters` lists what moved (`name`, `slot` such as
  `extent.distance`, and the `parameter` the slot uses now) and its `notes`
  say it (`depth is now a user parameter (10 mm); Extrude1 distance is d3
  = depth * 2`); a preview of the edit says it in its `infos` and moves
  nothing. `depth = depth * 2` is a circular reference, as above. To move
  a feature's own parameter as it is, use `move_to_user_parameters`
  ([Move to User Parameters](parameters.md#move-to-user-parameters)).
- A driven sketch dimension has a read-only **reference parameter**:
  the next free `d<n>`, commented `Sketch1 length (driven)`,
  kind `reference` in the `parameters` query, owned by the sketch. Its
  value is what the dimension measures, set each time the sketch solves;
  its expression is that value as a number. It can be renamed and used in
  expressions; `set_parameter` with a value, an expression or a unit is
  refused. `sketch.set_dimension` on the dimension makes it driving, and
  the reference becomes its model parameter under the same name;
  `sketch.set_driven` makes a driving dimension's own parameter its
  reference, keeping the name.
- A reference's value is known only after its sketch: only features after
  the sketch in the timeline may use it, directly or through other
  parameters' expressions, and the sketch's own driving dimensions and
  pattern spacings and angles (next items). A use by a feature before the
  sketch, by a parameter such a feature uses, or by another value of the
  sketch itself (an offset's distance, a text, its placement; a 3D
  sketch's patterns too) rejects the command with an error naming the
  reference, its dimension, the sketch and, for a value of the sketch, that
  value in words (`d3 is what the driven dimension k7 of Sketch1 measures:
  Sketch1's offset distance cannot use it (through parameter d8); only its
  dimensions, pattern spacings and angles, and the features after Sketch1
  can`); so does a `reorder_feature` that would make one
  (`can_reorder` tells). A parameter no feature uses may use it.
- **A driving dimension may use a driven dimension of its own sketch**,
  directly or through parameters (`(d1 - d2) / 2`), when it
  cannot move what that driven dimension measures. The sketch then solves
  in stages: without the dimensions that use references first, where the
  driven dimensions they cannot move measure; then with those users at the
  measured values, and so on until the whole sketch solves. A recompute
  takes changed measurements through all stages, and the reference stays
  read-only. A dimension can move what a driven one measures when their
  geometry is connected through constraints, dimensions, patterns or
  offsets by entities that are not already fully constrained (or fixed)
  without the dimensions that use references. A command that makes such a
  dependency, directly or through other driven dimensions, is refused
  with the dimensions and parameters named (`Sketch1: k6 (d2) uses d3 and
  can move what the driven dimension k7 (d3) measures, so d3 would depend
  on itself. …`); so is an edit that later connects them (removing the
  constraint that fixed the measured geometry). A value whose measurement
  the whole solve still moves fails the sketch with what moved it.
- **A sketch pattern's spacing (either direction) or circular angle may
  use a driven dimension of its own sketch**, directly
  (`sketch.edit_pattern` with `"spacing": ["d5", 10]`) or through
  parameters (its own `d6` set to `d5`), as a driving dimension does: the
  pattern is solved in the stages above, left out of the first ones (its
  copies stay where they are) and put back once the driven dimensions it
  uses are measured, so the copies are placed by the measured value and
  follow it in the same recompute. A pattern that uses a reference moves
  only its copies: the originals need not be fully constrained. A pattern
  whose copies can move what a driven dimension it uses measures (a
  driven dimension that measures a copy, a copy constrained or
  dimensioned to the measured geometry) is a circular dependency, refused
  the same way with the pattern named (`Sketch1: the pattern k8 (d3, d4)
  uses d3 and can move what the driven dimension k7 (d3) measures, so d3
  would depend on itself. A pattern's spacing or angle can use …`), at the
  command and in a recompute. Pattern counts are plain numbers, not
  values. A 3D sketch's planar patterns keep the rule above.
- Deleting a driven dimension deletes its reference unless a parameter or
  a feature still uses it; deleting its sketch likewise. A reference still
  used becomes a user parameter with its last value as a fixed number.
- A driven dimension's `reference` in a sketch definition (`add_feature`,
  `edit_feature`: `{"type": "length", "line": "c1", "driven": true,
  "reference": "height"}`) names its reference parameter: the
  sketch's own reference keeps it; a user parameter becomes the sketch's
  reference (its expression its value until the sketch measures it, the
  reference's comment when it had none), and the ordering rule above
  applies to its uses; anything else is left alone and the dimension gets
  the next free `d<n>`. The .f3d, .ipt and FreeCAD imports give a driven
  dimension the source file's parameter of it this way (a named FreeCAD
  reference constraint's, where the dimension measures the constraint's
  value), and add the sketch without these references when the model
  refuses one.
- **An angle of more than one turn where one turn is the most**
  warns: a move's or move face's rotation
  (`transform.angle`), a revolve's angles, a draft's, a chamfer's angle,
  an extrusion's tapers, a hole's taper, countersink and tip angles and a
  construction plane's angle. A JSON number there is radians, so
  `"angle": 90` meant as degrees turns by 5156.6°; the feature succeeds
  with the warning `Move1 angle: 90 is read as radians (5156.6°); write
  "90 deg" for degrees` (in its `warnings`, the timeline's `error`, and
  the `add_feature` or `edit_feature` result's `warnings`), or a failed
  feature's error ends with it. A value that is not a short number in
  radians (`"720 deg"`) says `Revolve1 angle: 720° is more than one turn`.
  Only a number as typed warns, with or without a sign and a unit (`90`,
  `-7`, `"450 deg"`): an angle computed from parameters or
  functions (`"d1"`, `"d660 + step"`, `"d1 + 30 deg"`), such as
  construction planes stepping round an axis, may pass a turn without a
  warning. Helices, coils, a sweep's twist and other slots that take several turns
  never warn (`parameters::one_turn_slot`, `recompute::turn_warnings`).
- Parameters are evaluated in dependency order. Cycles, unknown names,
  syntax errors and unit mismatches reject the command. Renaming a
  parameter rewrites the expressions that use it (features refer to
  parameters by id).
- A parameter change recomputes only the features whose inputs changed
  value; a parameter command that changes no value (a rename, a comment,
  an equivalent expression) recomputes nothing.

Defaults are metric ([docs/architecture.md](../../../../docs/architecture.md#units)):
leaving out a unit means millimetres (degrees for angles). A new document
and a design file without `units` are in mm and degrees, and bare numbers
in expressions take the document's unit. `export` writes STEP and IGES in
mm (`unit`), `import_file` reads STL and OBJ in mm (`unit_mm` 1),
`sketch.import_dxf` reads a drawing that names no unit in mm; a file's own
units (STEP, IGES, a DXF's `$INSUNITS`, an .f3d design's) are kept. A
`thread` or tapped `hole` without a `standard` is ISO metric. Densities
are g/cm³ (a body without a material has none, and no mass),
masses kg, moments of inertia
kg mm². Tests: `api::metric_defaults_tests`, `tools/ui-units-test.sh`.

### Formulas in the style of spreadsheets

Expressions also take the syntax and functions of spreadsheet formulas,
as a superset: every expression of the plain syntax parses and evaluates
the same with them. The full rules are in `core/expr/src/lib.rs`
(grammar, rules 13 to 22); tests `core/expr/src/tests.rs`.

- Function names and `PI` are case-insensitive (`FLOOR`, `Floor`,
  `floor`; `pi`); parameter names, units and `E` are not. A parameter
  name that is a function or `PI` in any case (`Max`, `pi`, `Sum`) is
  reserved: `add_parameter` and `rename_parameter` refuse it, and a design
  file or an import with such a parameter renames it (`Max_1`, a load
  warning or an import report row) and rewrites the expressions,
  configuration rows and features that use it.
- Inside parentheses a single `=` compares (`if(GridX = 6; a; b)`), the
  same as `==`. At the top level of a slot, `name = expression` still
  names the slot's parameter.
- Rounding: `round(x; [digits])`, `roundup`, `rounddown`, `trunc(x;
  [digits])`, `int(x)`; to a step `floor(x; [step])`, `ceiling(x; [step])`
  (and `ceil`), `mround(x; step)`: `floor(d1; 0.5 mm)`. Digits count in
  the default unit of the value's dimension; a step has the value's
  dimension and the result keeps it. `round`, `floor` and `ceil` with one
  argument are unchanged.
- Integers: `mod(a; b)` (sign of `b`, and 0 where `a / b` is a whole
  number up to floating point noise, as in `mod(3 in; 1 in)`; `%` stays the
  exact remainder with the sign of `a`), `quotient(a; b)`, `even(x)`, `odd(x)`. Aggregates: `sum`,
  `average`, `median` (one dimension), `product` (dimensions multiply).
  `clamp(x; low; high)`.
- Choice: `ifs(c1; v1; ...)`, `switch(x; k1; v1; ...; [default])`,
  `choose(i; v1; ...)`, `iferror(x; fallback)` (division by zero, a value
  out of range, no match; not unknown names or unit errors).
- `let(name1; value1; ...; result)`: names local to the formula, not
  parameter references (a parameter's `dependencies` do not list them);
  a name may not be a parameter's.
- `value(x; "mm")`: the number of `x` in the unit, unitless (15 for
  `d1` = 15 mm). Quoted text is accepted only there.
- `radians(x)`, `degrees(x)`: an angle from a plain number in degrees or
  radians, so `sin(radians(30))` is 0.5. `PI()` is `PI`.
- Texts in quotes, `&`, `concat`, `text`, `left`, `right` and `len`:
  see [Text parameters](parameters.md#text-parameters). A text is never
  a number: a slot that takes a number refuses one.

### Fractional inch display and input

A design keeps how it shows lengths, apart from its length unit
(`set_units`, which typed bare numbers are read in): `decimal`, decimals
of the unit (the default, also for a design file without the field),
`fractional_inches` (`122 1/2"`) or `feet_inches` (`10' 2 1/2"`). It is
saved with the design (file field `length_display`, left out for
decimals; a name a later version wrote that this one does not know opens
as decimals with a warning). The display changes only texts: the unit,
the stored lengths, the expressions as typed and their values stay as
they are. Code: `core/model/src/document/length_display.rs`,
`core/model-api/src/length_display.rs`; the texts:
`app/framework/LengthUnits.hpp` (`fractionalLengthText`).

| Command | Fields | Result |
|---|---|---|
| `set_length_display` | `display`: `decimal`, `fractional_inches` or `feet_inches` | `{"display"}`; undo step `Length Display` (nothing to recompute), none when nothing changes; another name refused (`“eighths” is not a display of lengths: one of decimal, fractional_inches, feet_inches`) |

- **The `document` query's `units`** has the display as
  `length_display`, beside `length` and `angle`.
- **The application's texts** (sketch dimension values and their
  tooltips, the dimensions shown outside sketch mode, Measure's lengths
  and distances): rounded to the nearest 1/64 inch, the fraction in
  lowest terms and a space before it (`1 5/8"`, `3/4"`, `12"`); with
  feet from a whole foot up (`2 1/2"`, `1' 0"`, a length that rounds up
  to a foot carries: 11.999 in is `1' 0"`); a sign in front of a
  negative length (`-10' 2 1/2"`); zero, and what rounds to it, `0"`.
  Each text typed back reads as the length shown. Areas, volumes and
  coordinates stay decimals of the unit.
- **Fractions in expressions** (every value text, the shared parser of
  `core/expr`, whatever the display): a mixed number, a whole number and
  a fraction of whole numbers with a space between, is one value (`1 5/8`
  is 1.625; `1 5/8"`, `1 5/8 in` 1.625 inches), and so is a fraction the
  inch mark follows (`5/8"`); either can be the inches after feet
  (`10' 2 1/2"`, `3' 1/2"`). They bind as one number does: in an inch
  design `1 5/8 - 7/8` and `(1 1/2)/2` are 0.75 in. A fraction without
  the inch mark is a division (`5/8`, `1/2 in` is one over two
  inches), a hyphen subtracts (`1-5/8` is `1 - 5/8`), decimals make no
  mixed number, and decimal feet and inches (`3' 6.5"`) are decimals.
  Only right after a foot mark, with no space before it, a hyphen joins
  the inches with the inch mark that follow, as `.f3d` designs write feet
  and inches and store their values: `0'- 3/4"` is 0.75 in, `10'-2 1/2"`
  122.5 in, `3'-6"` 42 in; `3' - 6"` and `3'-6` subtract.
  A parameter keeps its expression as typed and recalculates from it.
- An exported script sets it with `set_length_display` after
  `set_units`.

Tests: `core/model-tests/api/src/fractional_inches_3252_tests.rs` (the
reported values and formulas in a sketch dimension, a formula that
recalculates, the command, undo, the file and a file with an unknown
display), `core/expr/src/tests.rs` (`fractional_inch_literals`),
`app/tests/length_units.cpp` (`fractionalTests`: the texts). The dialog:
[app/COMMANDS.md](../../../../app/COMMANDS-3.md#fractional-inch-display-mitcad3252).

### Refused expressions in words

A parameter command refused for its expression or a limit (`add_parameter`,
`set_parameter`: a syntax error, a name that is no parameter, a value of
another kind, a division by zero) says what is wrong and where in words,
without the parser's byte offset and without a `parameter X:` before it;
the model's own text, with the offset, is the agents' detail, in the
refusal's last line ([Errors: message, places and
detail](#errors-message-places-and-detail)):

```json
{"cmd": "add_parameter", "name": "cabinet_lenght", "expression": "table_lenght+sheet_thickness", "unit": "mm"}
```

is refused with

```text
The expression of cabinet_lenght uses table_lenght, which is not a parameter.
[placed: {"message":"The expression of cabinet_lenght uses table_lenght, which is not a parameter.","detail":"parameter cabinet_lenght: unknown parameter table_lenght at byte 0"}]
```

- **The sentences.** `The expression of X uses Y, which is not a
  parameter.`, `The expression of X cannot be read: …` (a syntax error),
  `The expression of X cannot be worked out: …` (an evaluation error);
  for a limit `The minimum of X uses Y, …` and the same with `maximum`
  and `step`. User-given parameter names stay in them (they may look like
  a sketch's ids, `p1`).
- **A near miss.** A name that is no parameter but close to one (a letter
  wrong, missing, extra or two swapped, or another case; one edit for a
  name of 3 to 5 letters, two for a longer one, none for one or two
  letters) is offered: `… which is not a parameter. Did you mean
  table_length?`; never the parameter's own name.
- **While it is typed.** `formula_help`'s `error` is in the same words
  ([Formula assistance](parameters.md#formula-assistance)). The `evaluate`
  query's refusal of an expression (a value field's check) is in the same
  form as a command's.

Code: `core/expr/src/parser.rs` and `eval.rs` (`ParseError::message`,
`EvalError::message`), `core/expr/src/table.rs` (`TableError::message`,
`ParameterTable::refusal_message`, `eval_message`, `near_name`),
`core/expr/src/near_name.rs`, `core/model-api/src/lib.rs`
(`parameter_refusal`), `formula_help.rs`, `evaluate.rs`. Tests:
`core/expr/src/tests.rs` (`refusals_in_words_have_no_offsets_and_offer_a_near_miss`),
`near_name.rs`'s own, `core.model.api`
(`core/model-tests/api/src/parameter_refusal_words_tests.rs`), the UI
tests `tools/ui-parameter-error-put-right-test.sh`.

## New designs in other units

A design's length unit is its own (`set_units`, [Timeline and
parameters](#timeline-and-parameters)), and a new design starts in
millimetres. The application's Preferences › Design › Default units for
new designs makes new designs start in another unit, as
their initial state rather than a change: no undo step, and the design
is not modified, as a new design in millimetres is not. Three ways make
one:

- `Document::new_design_in(kernel, length)`: as `Document::new_design`
  (the root and an active `Component1`, [Design policy](#design-policy)),
  with `length` as the document's length unit; bare numbers in its
  expressions are read in it (`1` is 25.4 mm in inches). The bridge's
  `new_design_document_in(unit)` takes the unit's name and refuses a name
  that is not a length unit.
- A project's `new_design` with `units` ([Folders and designs](documents.md#folders-and-designs)):
  the file `mitcad_model::file::empty_design_in(length)` writes, the same
  as `Document::new_design_in(..).to_json()`; a name that is not a length
  unit, a value that is not a string, or `units` with `text` is refused
  and nothing is written; `null` is as left out.
- `mitcad_model::file::parse_length_unit(text)` reads the unit's name as
  `set_units` does (`mm`, `cm`, `m`, `in`, `ft`, …).

The unit is saved in the file's `units` as any design's; a design opened
or imported keeps the units of its file, and an open design is never
changed by these.

Tests: `a_new_design_can_start_in_other_units`
(`core/model-tests/api/src/metric_defaults_tests.rs`, mock kernel),
`a_new_design_takes_the_units_given` (`core/vcs/src/tests/folders.rs`);
the application's in `tools/ui-units-test.sh`.

## Bindings: values from expressions

A body's appearance and material, a face's appearance, a feature's
suppression and the visibility of a body or an occurrence can follow an
expression of parameters instead of a value set by hand
([docs/configurations.md](../../../../docs/configurations.md), "Bindings"). A
configuration only sets parameters, and these follow; they work as well
in a design without configurations. Code:
`core/model/src/document/bindings.rs`.

| Set by | `expression` | Undo step |
|---|---|---|
| `set_body_appearance` | a text: an appearance id, else the name of one appearance (`switch(Color; 'Black'; 'paint_black'; 'White'; 'Paint - White'; 'plastic_white')`) | `Set Appearance of Body1` |
| `set_face_appearance` | as above, for the faces given | `Set Appearance of Face of Body1` |
| `set_body_material` | a text: a material id, else the name of one material | `Set Material of Body1` |
| `set_body_visible` | a condition: shown while it holds | `Show Body1 When` |

An occurrence's visibility takes a condition the same way:
[`set_occurrence_visible`](assemblies.md#component-commands-and-queries).

A feature's suppression follows a condition the same way:
`suppress_feature` with `expression` ([Timeline and
parameters](#timeline-and-parameters)), undo step `Suppress Extrude2 When`.
The features of a linked design take one too, its base feature among them,
as they are suppressed by hand: the condition is this design's and stays
through Update Link. Those of the assembly around a design edited in place
are refused.

```json
{"cmd": "suppress_feature", "uid": "F3", "expression": "Holes == 'No'"}
{"cmd": "set_body_visible", "uid": "F2.b0", "expression": "Lid == 'Yes'"}
{"cmd": "set_occurrence_visible", "occurrence": "O1", "expression": "w > 40 mm"}
```

- **The value and the expression are alternatives.** A command gives
  one of them; both are refused. Setting the value by hand removes the
  expression in the same undo step (`Hide Body1`, `Unsuppress Extrude2`).
  An empty `expression` removes the expression and keeps the value it
  gave (`Clear Appearance Expression of Body1`, `Clear Show When of
  Board:1`, `Clear Suppress When of Extrude2`). The same expression again
  is no undo step.
- **Checked when set.** The expression must evaluate with the design's
  parameters: an appearance's or a material's must give a text, a
  condition a number (true when it is not 0: `Color == 'Black'`,
  `Length > 1 m`, `and(Tables == 1; Power == 1)`). A condition compares
  with `==`; a single `=` outside parentheses is refused (`use '==' to
  compare, not '='`). A text that names no
  appearance or material is accepted and gives the warning below.
- **Values follow.** Every command settles the bound values after its
  edit, in the same undo step: changing `Color` in Change Parameters, a
  configuration row, a CSV import or undo all switch the look. The value
  is stored next to the expression, so readers that ignore bindings (the
  exports, older versions) see the value as if it were set by hand.
  - A changed suppression recomputes from that feature on, as
    `suppress_feature` does; the features before it keep their results.
  - Appearance, material and visibility recompute nothing.
  - A material that follows an expression gives the body the new
    material's appearance by the rule of [Materials](app-and-agents.md#materials): unless
    the body's appearance was set by hand or follows an expression of its
    own.
- **Warnings.** A text that names no appearance or material, or names
  two, gives the body a warning, and the body has the default look: no
  appearance of its own (its material's) or no material of its own (its
  component's). A face shows the body's look. A condition that cannot be
  evaluated (a text, a parameter that is gone) leaves the value as it
  was, with a warning.
- **Parameters.** Renames rewrite the expressions (in the rename's undo
  step). A parameter that a binding uses cannot be deleted: `parameter
  Color is used by the appearance of Body1`. A feature's own parameter
  that a binding uses stays as a user parameter when the feature is
  deleted, unless what is bound goes with the feature: its own body, its
  own suppression, an occurrence of the component it made. Tests:
  `core/model-tests/appearance/src/own_binding_params_6713_tests.rs`.
- **Queries.**
  - `bodies`: `appearance_expr`, `material_expr`, `visible_when` and
    `face_appearance_exprs` (`{face name: expression}`) when bound, with
    `dependencies` (the parameters the body's bindings use) and
    `warnings` (one line each, `appearance: there is no appearance Gloss
    Purple; the body has the default look`).
  - `timeline` and `feature`: `suppressed_when`, `dependencies` and,
    when the condition cannot be evaluated, `binding_warning`.
  - `components`: each occurrence of the tree has `visible_when`,
    `dependencies` and `warnings`.
- **Design file.** A body keeps `appearance_expr`, `material_expr`,
  `visible_when` and `face_appearance_exprs` beside its values, a feature
  `suppressed_when` beside `suppressed`, an occurrence `visible_when`
  beside `visible`. Opening the file settles the values with the file's
  parameters.

## References to geometry

Every feature or query that takes a plane, an axis, a point, a face, a
body or sketch curves takes it in one form (`GeomRef`,
`core/model/src/features/geom_ref.rs`):

| JSON | Meaning |
|---|---|
| `"xy"`, `"xz"`, `"yz"` | origin planes; frames XY: x = +X, y = +Y; XZ: x = +X, y = -Z (normal +Y); YZ: x = -Z, y = +Y (normal +X) |
| `"x"`, `"y"`, `"z"`, `"origin"` | origin axes and point |
| `"F5"` | the datum (plane, axis or point) of construction feature F5; a joint origin's is a frame: a plane, an axis (its z axis through its origin) or a point (its origin), whichever is wanted, as a mount frame below |
| `{"body": "F2.b0", "face": "F2:end(r{c5})"}` | a face; a plane when planar (outward normal), an axis when a cylinder, cone or torus |
| `{"body": "F2.b0", "edge": "E{…\|…}"}` | an edge; an axis (straight: along the edge's curve; circular: through the centre) or a point (a circle's centre, a line's middle) |
| `{"body": "F2.b0", "vertex": "V{…\|…\|…}"}` | a vertex; a point |
| `{"body": "F2.b0"}` | a body (a face feature's tool) |
| `{"sketch": "F1", "curve": "c4"}` | a sketch curve; a line is an axis from its start to its end, a circle or an arc (where an axis is wanted: pattern, align, move) the axis through its centre normal to the sketch, and where a point is wanted its centre (of a 3D sketch too). `"curves": ["c1", "c3"]` several, neither all (a face feature's tool; open curves too) |
| `{"sketch": "F1", "point": "p3"}` | a sketch point |
| `{"origin": [x, y, z], "normal": [x, y, z], "x_axis": [x, y, z]}` | a fixed plane (`x_axis` optional) |
| `{"origin": [x, y, z], "direction": [x, y, z]}` | a fixed axis |
| `{"point": [x, y, z]}` | a fixed point |
| `{"mount": "F7:mount(end_b)"}` | a derived part's mount frame: a plane, an axis (its z) or a point (its origin); of another component with a `datum_links` link of the part ([Geometry of other components](construction-measure.md#geometry-of-other-components)) |
| `{"feature": "F4"}` | a curve feature's curve as a line: where a line or an axis is wanted (a construction plane's, axis's or point's `line`, `line1`, `line2` or `edge`, a coordinate system's axes), taken when its curve is one straight piece (a Curve Through Points of two points made Straight, a Composite Curve or a Move of one line), from its start to its end. A curve of several pieces or a curved one is refused when the feature computes ("CurveThroughPoints3 is not one straight line"); a feature that makes no curve when it is added |

- Frames: an origin plane has the frame above. A planar face and a fixed
  plane without `x_axis` have the model origin projected onto the plane
  as origin and the model X axis projected as x axis (Y when the plane
  faces ±X), with the face's outward normal; sketches on faces, mirror
  planes, primitives and extents to faces all use it.
- The axes of cylinders, cones, tori and circular edges point along their
  largest component (+Z for a hole along Z).
- A face name may name the pieces of a split face when they lie on one
  surface; an edge or vertex name must name one (`#k`).
- Older files' forms with a `"type"` (`{"type": "origin_plane", "plane":
  "yz", "offset": d}`, `{"type": "origin", …}`, `{"type": "plane" | "face"
  | "edge" | "vertex" | "construction" | "fixed" | "sketch_curve" | "line"
  | "body" | "sketch", …}`; a face without `body` means the feature's own
  body) are read and saved in the forms above.

### Paths

A path (of a sweep, a pipe or a path pattern, a sweep's guide rail, a
loft's centre line or rails, a rib's or web's curves, a construction
plane or point along a path) is a `PathRef`:

| JSON | Meaning |
|---|---|
| `{"sketch": "F1", "curves": ["c1", "c4"]}` | curves of a sketch (any order), joined end to end |
| `{"sketch": "F1", "curves": ["c1"], "chain": true}` | also every curve joined to them end to end (construction curves only when listed) |
| `{"sketch": "F1", "curve": "c1"}` | one curve; a circle starts at its `start_angle` (the sketch x axis by default) and runs counter-clockwise |
| `"reversed": true` (with `curves` or `curve`) | the same curves, the other way (a 3D sketch turned back into 2D keeps its paths' direction this way) |
| `{"body": "F2.b0", "edges": ["E{…}", …]}` | connected edges of a body, in order; each name must name one edge |
| `{"body": "F2.b0", "openings": [{"opening": {…}, "at": [[x, y, z]]}]}` | free edges of a surface body, with or without named `edges` ([Free edges as paths](sweeps-surfaces.md#free-edges-as-paths)): sweeps, pipes, loft rails, path patterns, and construction planes and points along a path |
| `{"start": [x, y, z], "end": [x, y, z]}` | a fixed line |
| `{"helix": {"center": [x, y, z], "axis": [x, y, z], "x_axis": [x, y, z], "radius": r, "pitch": p, "start_angle": a, "end_angle": b}}` | a fixed helix: the points `center + r (cos t x + sin t (axis × x)) + p t / 2π axis` (`x` is `x_axis` made square to the axis) for `t` from `start_angle` to `end_angle` (radians, either way round: the path runs from the first to the second); `p`, the rise per turn counter-clockwise about the axis, is negative for a left-handed helix |
| `{"fixed_curves": [{"type": "line", "start": [x, y, z], "end": [x, y, z]}, {"type": "conic", "center", "normal", "x_axis", "major", "minor", "start", "end", "closed"}, {"type": "spline", "degree": d, "poles": [[x, y, z], …], "weights": [w, …], "knots": [k, …]}]}` | fixed curves in model space, joined end to end: lines, circle or ellipse arcs (`center + major cos t x_axis + minor sin t (normal × x_axis)` for `t` from `start` to `end`), B-splines (`weights` left out: not rational; the full knot vector, `poles + degree + 1` knots, never decreasing); the FreeCAD import's edges that lie in no plane, a conical helix as its file stores it. Not a construction plane's or point's path, nor a path pattern's |
| `{"feature": "F5"}` | the curve of an Intersection Curve before the feature, in its component, or with a construction feature's `datum_links` in another ([Intersection Curve](sketch-3d.md#intersection_curve)); every path takes it, and ribs' and webs' curves when it lies in one plane; a curve in several separate runs is refused ([Curves in several runs](sketch-3d.md#curves-in-several-runs)) |

A Pipe's or Sweep's path (and a sweep's guide rails and auxiliary curve)
may also be curves of a 3D sketch: `{"spatial_sketch": "F3", "curves":
["c3", "c6"], "reversed": false}`, with `"chain": true` for chain
selection ([Pipe and Sweep along 3D sketch curves](sketch-3d.md#3d-sketch-curves-as-paths));
a loft's centre line and rails and the other paths do not take it.

A Sweep's `path` alone may also be connected curves of several sources:
`{"joined": [{"sketch": "F1", "curve": "c8"}, {"feature": "F3"}, {"body":
"F2.b0", "edge": "E{…}"}], "chain": false}`, the picks a [Composite
Curve](sketch-3d.md#composite_curve) takes, joined by its rules and refused in
its words where they branch, overlap or leave a gap; `chain` as there.

A path runs from the free end of the first listed curve or edge when it
ends the chain, else along the first listed curve's own direction (a
closed chain from that curve's start); `"reversed": true` runs it the
other way. A path may not branch or have
gaps; a closed curve is a path by itself. A path pattern's path is a
sketch line, arc or circle, a chain of sketch lines and arcs (`{"sketch":
"F1", "curves": ["c1", "c2"]}`), connected edges of a body
(with the pattern's `tangent_chain`), or a fixed line.

## Feature definitions

The `def` of `add_feature`, `edit_feature` and `preview`, and the `def`
the `feature` query returns. Design files store the same fields with
parameter names. Each type is a module `core/model/src/features/<type>.rs`.
Lengths in millimetres, angles in radians; every length, angle, quantity,
fraction and factor is a value ([Values](#values)).

Shared rules:

- `operation`: `new_body`, `join`, `cut`, `intersect`, or `new_component`
  (new bodies in a new component placed in the feature's component, see
  [Components and occurrences](assemblies.md#components-and-occurrences)),
  for an extrude and a revolve also `new_bodies` and `new_components`, one
  for each selected area ([New Bodies and New
  Components](solid-features.md#new-bodies-and-new-components));
  `participants`: the bodies a join, cut or intersection works on (all
  bodies when empty or left out). Their results are described under
  [extrude](solid-features.md#extrude); "as for extrude" elsewhere means the same.
- A feature that asks for something the geometry kernel cannot do fails
  with a message starting `unsupported: ` (`mitcad_model::features::UNSUPPORTED`);
  the .f3d importer then falls back to the body the file stores.
- A face or edge that a later edit removed is explained (`face X no
  longer exists after Fillet2`, `... does not exist because Fillet1 is
  suppressed`).
- A feature an importer left a note on (a fallback, a partial item) is
  `warning` too, and a placeholder of an item the file had suppressed or
  failed is suppressed with that note ([The import's outcomes on the
  timeline](import-export.md#the-imports-outcomes-on-the-timeline)).
- A feature that succeeds with a caveat has warnings (`timeline` status
  `warning`): a fillet or chamfer whose made faces reach out of the body
  (a folded or spiked corner, [fillet](dress-ups.md#fillet)), a fillet built as rings
  about its circles that leaves an edge on a face it runs onto, a sketch
  text whose font is not installed. A warning reports a fault in the
  result, never the method that built it: a dressup built
  as rings, over cut-outs or with the kernel's own tangent chains warns
  only where its result is faulty.
  Evaluators call `EvalContext::warn` (`warn_at` with the warning's
  places); `Kernel::notes` gives what is wrong with a shape the geometry
  kept (`geometry::Shape::notes`), `Kernel::note_places` their places
  ([Notices](#notices)).
- What is worth knowing of how a feature was built but needs no action is
  information: its status stays `ok`, its `level` is `info`,
  each an `info` notice after the warnings, listed in the `feature` query's
  `infos` and a preview's `infos` (beside its `warnings`). `infos` keeps
  the model's own text, with the names of the faces and edges it is about;
  the notice says it in plain words and has them as its places, and the
  command panel shows the notice. A fillet or
  chamfer built 0.1 % smaller than asked says so: where OCCT fails at the
  exact size because the dressup takes a face away and builds 0.1 %
  smaller, which leaves a strip of 1e-3 of the size where the face was,
  the strip is removed (its neighbours extended to meet, the dressup's face
  taking its names) and the info stays. A strip with more than 16 faces
  beside it stays (OCCT's defeaturing grows every one of them
  by the strip's whole extent and intersects each with each; a strip along
  a rounding of 44 edges round a circle took minutes and gigabytes), and
  so does a strip beside a face on a torus that passes through its own
  axis with a hole narrower than a strip (major radius no larger than
  minor and below the strip width: grown into the whole torus, its
  intersections do not end). Where
  a strip stays (it has that many faces beside it or such a torus, or its neighbours
  cannot be extended to meet, as the disc a frustum's rim under a
  spherical cap leaves when rounded so that the ball touches the cap at
  its pole only), the feature has a warning instead of the
  info, its places the strips: "the fillet is built 0.1 %
  smaller than asked and leaves a sliver of a face it should take away: at
  its exact size the geometry kernel cannot build it". A size that is
  larger than fits by up to 0.1 % is refused with the size that fits, not
  built smaller. A
  dressup that takes a face away
  and that OCCT builds at its size (the port's patch 1100: a pocket's walls
  as high as the bevel of their top edges) has no note. Evaluators call
  `EvalContext::inform`; `Kernel::infos` gives the geometry's
  (`geometry::Shape::infos`).
- What a feature's panel points out while it is open, but the user
  accepts with the result, is a remark: a fillet's or a
  chamfer's tangent chain that stops where other sharp edges meet, the
  edges that continue it left sharp ([fillet](dress-ups.md#fillet), `tangent_chain`).
  A remark is no warning and does not count in the feature's `level` or
  `status`: once the feature is accepted nothing in the application marks
  it. Agents keep the fact: each remark is an `info` notice with its
  places, after the feature's other notices, in the `timeline` and
  `feature` queries, a preview's `notices` (without `target`) and the
  results of `add_feature` and `edit_feature`, and its message is listed
  in their `remarks` (the plain words). `design_review` does not count
  it. The command panel shows a preview's `remarks` in its message line
  as information, after its infos; the pointer over the message paints
  their places. Evaluators call `EvalContext::remark` (`warn_notes`
  takes the geometry's); `Kernel::remarks` gives the geometry's with their
  places (`geometry::Shape::remarks`, kept with the feature's result in
  the result store, not in a stored shape).

## Feature inputs

What a feature picked and its result no longer shows, kept with the
feature's result so that the application can draw it where it was when
the feature is selected or hovered on the timeline (`app/COMMANDS.md`,
"Timeline feature inspection"; code: `core/model/src/features/inputs.rs`,
`core/model-api/src/feature_inputs.rs`, the kernel's
`Kernel::edge_polylines`, `geometry/include/mitcad/geometry/input_edges.hpp`). A [Fillet](dress-ups.md#fillet) and a
[Chamfer](dress-ups.md#chamfer) keep their picked edges: the edges their sets name and
the edges bounding the faces their sets name (every edge of a set of every
edge), each edge once, as polylines in the component's coordinates. The
rounding or the bevel took those edges away, so the lines run where the
edges were in the body before the feature.

**Cheap by design.** The feature's build works the lines out once, from
the body before it, with the names it has just resolved (one kernel call
after the rounding or the bevel succeeded): each edge's curve cut into
straight pieces within the view's display tolerance (0.01 mm from the
curve, at most 5° between neighbouring pieces), a few kilobytes per
feature. They are kept with the result in the memory cache and in the
result store, so a warm open has them as a build does. The query only
reads them: asking it runs no geometry operation and never starts a
build. A kernel that cannot give them leaves the feature built, with
none.

| Query | Fields | Result |
|---|---|---|
| `feature_inputs` | `uid` (the feature) | `uid`, `name`, `stored` (whether the feature's last build kept inputs), `edges` (the picked edges, one polyline each: `[[x, y, z], …]`, millimetres in the feature's component; empty when none are kept) |

None are kept (`stored` false, `edges` empty) for a feature not built since
the document was read without building (its next build keeps them), one
that failed, is suppressed or lies after the history marker, and a
feature of a kind without picked inputs. A feature that does not exist is
refused (`feature F99 does not exist`).

The inputs are of kinds of their own, each a field of the answer, so
that other kinds (the faces of a Shell or a Draft, a Hole's points) can
follow beside `edges` without changing it.

Tests: `core/model-tests/features-solid/src/feature_inputs_tests.rs` (a fillet
of four edges keeps four polylines and the query, asked twice, makes no kernel
call; a chamfer of a face and an edge keeps each edge once).

## Commands

`command` takes one command object (`{"cmd": "<name>", …}`) or an array
of them. An array runs in order, each command its own undo step, and
stops at the first failure (`commands[2]: …`); the result is the array of
results.

Every result has `"recomputed"`: the number of features the command
evaluated (results from the cache, including a preview's, are not
counted), and `"error"`: the first failed feature (`"Fillet1: …"`) or
null. A command that took results from the [result store](#result-store)
has `"restored"`, their number. A failed feature does not reject the
command: it is skipped, and the `timeline` query shows its error. When
any feature fails, the result also has `"failed_features"`: each one and
whether this command added or edited it ([Failed features in command
results](#failed-features-in-command-results)).

A command that brings a warning to a feature that was there before it
says so in its result: `"warnings"` lists each warning such
a feature has now and did not have before the command, as
`"<feature's name>: <warning>"` in timeline order, the text the `feature`
query gives (with the names, for agents), and `"warning_messages"` says
the same in plain words. So `set_parameter`, `suppress_feature`,
`set_marker`, `undo` and the others tell, for example, that a driven
dimension split an extruded profile and the extrude kept its region as
the pieces (`"Extrude1: region r{…} found as r{…} + r{…} after a change in
Sketch1"`), without a look at the timeline; a warning that stays as it
was is not repeated, and one that goes brings nothing. In `add_feature`
and `edit_feature` they come after the feature's own warnings (which are
without its name; no `"warning_messages"` there); in a sketch command
after its own, in both lists. A feature the command added is left out
(`add_feature` gives its own, an import reports its items). A command
whose `"warnings"` say something else (an export's, a count) keeps them
as they are. In every case each is also a warning among the result's
`"notices"`, with the feature's uid as its `target` and its places.
Tests: `core.model.sketch-refs` (`profile_selection_tests.rs`), `cli.mcp`
(`mcp-test.py`, with `"timeline": "none"`).

### Timeline and parameters

| Command | Fields | Result |
|---|---|---|
| `add_feature` | `def`, `name` (optional), `component` (optional: a component's uid or name; the active component when left out), `after` or `index` (optional: where in the timeline, see [Adding a feature mid-timeline](#adding-a-feature-mid-timeline)); `fit_faces` and `shared` (a thread, at the marker: its faces fitted to it in the same undo step, [Fitting the face to the thread](holes-machine-elements.md#fitting-the-face-to-the-thread)); `uid` (optional: the feature's uid instead of the next one, refused when a feature has it; counting goes on after the larger of the two, [Scripts from the timeline](#scripts-from-the-timeline)); `pieces` (optional, with `uid`: what the feature remembers of the pieces of its splits, as the design file's `split_pieces`); `display_size` (optional, mm: a `construction_plane`'s (one side or `[width, height]`) or `construction_axis`'s drawn size, greater than 0 and at most 1 000 000; left out or null: none), `display_offset` (optional, `[x, y]` mm: how far a `construction_plane`'s drawing is moved) and `screen_size` (optional, true: Keep Screen Size; refused on another feature type before anything is added, [A construction plane's or axis's display size with its feature](construction-measure.md#display-size-and-keep-screen-size)) | `uid`, `name`, `parameters` (created); with `fit_faces` `fitted` and `fit_left`; for New Bodies and New Components `areas` ([what each area made](solid-features.md#new-bodies-and-new-components)); for a new-component operation placed beside a component that takes no components `placed_in`, `instead_of`, `placement_warning` ([Design policy](#design-policy)); one undo step, the display size in it |
| `edit_feature` | `uid`, `def` (same type); `display_size`, `display_offset` (optional, as for `add_feature`: null clears it, left out keeps it; refused before the feature changes) and `screen_size` (optional: left out keeps it); `name` (optional: the feature's name from now on, set in the same undo step; an empty one is refused before the feature changes) | `parameters` (created); `user_parameters` and `notes` when a value that uses its slot's own parameter kept that parameter as a user parameter ([Values](#values)); `areas` as for `add_feature`; when the edit makes a new component placed beside a component that takes no components `placed_in`, `instead_of`, `placement_warning` ([Design policy](#design-policy)); one undo step, the edit's label (`Resize Plane1` when only the display size changes) |
| `delete_feature` | `uid`, `dependents` (default false) | `deleted`: uids in timeline order; `notices` for the cut-scope exclusions it dropped ([Assembly scope for Extrude Cut](solid-features.md#assembly-scope-for-extrude-cut)). What a joint that goes as a dependent placed stays where it is, with what is joined to it |
| `suppress_feature` | `uid`, `suppressed` (default true), or `expression` (a condition: suppressed while it holds, `Holes == 'No'`; [Bindings](#bindings-values-from-expressions)); `dependents` (default false: with `suppressed: true`, the active features that use it too, [Suppressing with the dependents](#suppressing-with-the-dependents)) | with `dependents` `suppressed`: the uids whose suppression changed, in timeline order; undo step `Suppress Extrude2`, `Unsuppress Extrude2`, with an expression `Suppress Extrude2 When` (an empty one: `Clear Suppress When of Extrude2`) |
| `reorder_feature` | `uid`, `index` (new timeline index); `entries` (optional: of the timeline's entries at its new place, how many go before it; all when left out, [When components were made and copied](assemblies.md#when-components-were-made-and-copied)) | |
| `rename_feature` | `uid`, `name` | |
| `rename_body` | `uid` (body), `name`; or `formula` instead of `name`: a text formula the name follows ([Names by formulas](#names-by-formulas)) | with `formula`: `name`, the name it gives |
| `set_marker` | `position`: the number of features before the marker; `temporary` (default false); `hold_results` (default false, [Rolled-back results held](sketch-geometry.md#rolled-back-results-held)); `hold_placements` (default false: the results held as with `hold_results`, and the occurrences shown where they were, [Where a sketch edit shows the components](sketch-geometry.md#where-a-sketch-edit-shows-the-components)); `entries` (optional: of the timeline's entries at `position`, how many are before the marker, [When components were made and copied](assemblies.md#when-components-were-made-and-copied)) | |
| `add_parameter` | `name`, `value` (number in mm, or an expression) or `expression`, `unit` (optional), `comment`, `min`, `max`, `step`, `strict` ([Parameter limits](parameters.md#parameter-limits)), `group` (a path nested with `/`, made when it does not exist; [Parameter groups](parameters.md#parameter-groups)), and the form fields of `set_parameter` but `reset` ([Parameter forms](parameters.md#typed-parameters-and-parameter-forms)), one undo step | |
| `set_parameter` | `name`, and any of: `value` (number in mm or rad, written in the parameter's unit, or an expression; `true`/`false` for a boolean) or `expression`, `unit`, `comment`, `favorite`, `min`, `max`, `step`, `strict` ([Parameter limits](parameters.md#parameter-limits)), `group` (a user parameter's; `""` takes it out of its group, [Parameter groups](parameters.md#parameter-groups)), `type`, `published`, `label`, `help`, `widget`, `value_labels`, `value_pictures`, `visible_when`, `formula`, `reset` ([Parameter forms](parameters.md#typed-parameters-and-parameter-forms)); one undo step | `changed`: parameters whose values changed, the text parameters whose texts changed among them, whether `value` or `expression` was given |
| `rename_parameter` | `name`, `new_name` | |
| `remove_parameter_name` | `name`: a dimension's or a feature's parameter (or a driven dimension's reference) | `name`: its automatic name now (the next free `d<n>`), `rewritten`: the parameters whose expressions were rewritten ([Values](#values)) |
| `delete_parameter` | `name`; refused while something uses it, naming each (the `used_by` of `parameters`): a feature, another parameter, a binding, a dimension of a drawing sketch (`parameter Reach is used by a sketch dimension of the drawing Drawing1`), a drawing's dimensional constraint (`… by a dimensional constraint of the drawing Drawing1`), … | |
| `add_parameter_group` | `group`: a path nested with `/` (`Cabinet/Doors`); the parent groups it lacks are made too ([Parameter groups](parameters.md#parameter-groups)) | `group`: its path |
| `rename_parameter_group` | `group`, `new_group` (the whole new path) | `group`: the new path |
| `delete_parameter_group` | `group`: its parameters move to its parent group, its subgroups up a level | `moved`: the parameters that were in it |
| `set_parameter_group` | `names` (user parameters), `group` (`""`: out of their groups) | `group` |
| `set_parameter_group_properties` | `group`, any of `label`, `help`, `icon`, `collapsed`, `visible_when`, `published`, `order` ([Parameter forms](parameters.md#typed-parameters-and-parameter-forms)) | `group` |
| `order_parameter_group` | `group` (`""`: the top), `parameters` and/or `subgroups` in form order | `group` |
| `set_units` | `length`: the document's length unit (`mm`, `cm`, `m`, `in`, `ft`, …); optional, each in the same undo step: `sketch_length_decimals` (an object of length units by their symbols and their decimal places for sketch lengths, 0 to 12 each, [Sketch length decimal places](sketch-geometry.md#sketch-length-decimal-places)), `sketch_length_trim` (bool: decimal sketch lengths drop their trailing zeros), `sketch_angle_decimals` (0 to 12: sketch angles' places in degrees), `sketch_angle_trim` (bool) ([New-design sketch display](sketch-geometry.md#sketch-length-decimal-places)) | `changed`; one undo step for all of it: `Change Units to in` when the unit changes, else `Sketch Length Decimal Places` when only lengths' places change, `Sketch Angle Decimal Places` when only the angles' settings change, `Sketch Decimal Places` otherwise; none when nothing differs. Places beyond 12 are refused (`sketch lengths are shown with 0 to 12 decimal places, not 13`, `sketch angles are shown with 0 to 12 decimal places, not 13`), and a key that is no length unit (`“deg” is not a length unit`): nothing changes then, not the unit either |
| `group_features` | `features` (uids of a run of features next to each other in the timeline, in any order, none in a group yet), `name` (default the next free `Group<n>`) | `name` |
| `ungroup` | `name` | the features stay |
| `rename_group` | `name`, `new_name` | |
| `recompute` | `all` (default false): every feature evaluated again from the start, without cached or stored results ([Recompute All](#recompute-all)) | `notices`: one information for each drawing of an older design file whose views were pinned to the bodies shown (*Drawings in the design*), when there are any; with `all`, `changed` |
| `sketch.*` | see [Sketch commands](sketch-geometry.md#sketch-commands) | |

- New features go in at the timeline marker, which moves after them
  (with `after` or `index`, at that place before the marker).
- `add_parameter` and `set_parameter` reject commands containing both
  `value` and `expression`. `set_parameter` also accepts only `unit`,
  `comment`, `favorite` or `group`; a unit-only edit keeps the existing
  expression, so `10 mm` in `cm` stays 10 mm. A unit of another kind
  (a length to an angle or to no unit) keeps the number instead:
  an expression that is one number in the old unit
  (`0.2 mm`, as the `parameters` query's `shown_expression` gives `0.2`)
  becomes that number bare, read in the new unit (`0.2` without a unit,
  0.2 deg), in the same undo step, and only when no other parameter's
  value changes with it (else refused: "gap cannot change to Number: rim
  would change from 0.12 cm to 0.3 cm"); any other expression stays and
  is refused when it does not fit the new unit.
- Parameters copied from another document retain that document's default
  units for implicit units inside expressions. The `parameters` query and
  saved parameter record expose them as `expression_units` (`length`,
  `angle`). Editing the expression or applying a configuration keeps these
  defaults; the parameter's own `unit` takes precedence for its
  dimensions. Changing the destination document's units does not reinterpret
  these copied expressions. Their parameter references remain editable.
- `delete_feature` refuses while other features refer to the feature
  (`Extrude1 is used by Fillet1; …`); with `"dependents": true` they go
  too (the `dependents` query lists them). A cut whose `cut_scope` only
  excludes the feature's component or body does not refer to it:
  the delete goes ahead, the cut stays, and an exclusion of
  a body the feature made is dropped with an `info` notice.
  A joint that goes as a dependent (one on a face, an edge, a frame or a
  joint origin of what goes) leaves what it placed where it is,
  as `build_remove` and `delete_occurrence` do:
  its sides keep their pose, a move of them on the
  timeline taken into account (`Document::held_placements`), and so does
  every component that other joints, rigid groups, constraints and motion
  links join to them ([What stays when a joint
  goes](assemblies.md#occurrences-and-placements-in-commands)); only the
  joints to what goes are removed, and undo brings back the features,
  the joints and the occurrences' own placements. A free part of a
  flexible occurrence such a joint placed stays as that occurrence's own
  placement of it ([Flexible
  subassemblies](assemblies.md#flexible-subassemblies)). A joint deleted by
  itself (its own `uid`) lets what it placed go back where it was
  placed.
  The parameters the deleted features owned go with them, also when they
  use each other's in expressions, whichever way; one that something left
  uses (a feature, another parameter's expression) becomes a user
  parameter with its expression and value. The same holds for features
  that `delete_occurrence`, `build_remove` or several commands joined by
  `merge_undo` delete ([Merging steps](documents.md#undo-revisions-and-the-saved-state)).
  Tests: `core/model-tests/assembly/src/deleted_together_params_6722_tests.rs`.
- `reorder_feature` refuses a position where a feature would come before
  something it refers to (the `can_reorder` query asks first).
- Features after the marker are rolled back (not evaluated); suppressed
  features are skipped.
- `set_marker` with `"temporary": true` evaluates a command editor's
  rollback without adding an undo step, dropping redo or changing the
  revision. The editor must restore the original marker with the same flag
  before committing an edit or saving. Cancellation leaves the marker,
  history, revision and displayed results unchanged. Ordinary marker moves
  keep their existing undo behavior.
- After a command, new bodies get display names (`Body1`, `Body2`, … the
  next free number), which are saved. After an `add_feature` or
  `edit_feature` (sent itself, not run by another command), a new body
  that would get a `Body<n>` and is the only body of its component takes
  the component's name instead (New Component named Bracket,
  then an Extrude in it, makes the body Bracket), unless the component
  is the root, still has a default `Component<n>` name, is named by a
  formula, is linked (or in a linked design) or a library part, the body
  is a `base` or `derived_part` body, or another body has the name.
  Opening a design, Recompute All, Update Link, imports, links and the
  copy commands (Paste New, Make Unique) name new bodies `Body<n>` as
  before; the name comes and goes with the command's undo step. A second
  body in the component takes the next free `Body<n>`. A solid weld's bead
  is named `WeldBody<n>` instead, numbered with the other bodies (`Body1`,
  `Body2`, `WeldBody3`, `Body4`), and never takes the component's name.
- A timeline group stays a run: deleted features leave it, a feature
  added or moved between its members joins it, a member moved away
  leaves it (the only member takes the group along), an empty group goes.
  Saved as `"groups": [{"name", "features"}]`; a favourite parameter as
  `"favorite": true`.

#### Recompute All

`{"cmd": "recompute", "all": true}` evaluates every feature again from the
start of the timeline, with none of the results the memory cache or the
result store holds (`Document::try_recompute_all`); its result's
`recomputed` counts every feature it evaluated. The results of the run
become the cache; a cancelled run leaves the document, its results and its
cache as they were. What the run measures anew (a driven dimension's
value, a Flex item's nodes) is one undo step, `Recompute All`, when it
differs from the state, and `changed` is true; otherwise there is no step
and `changed` is false. A failed feature is reported as in every command
(`error`, `error_notice`, `failed_features`). The application's Manage ›
Design › Recompute All runs it. Test: `core.model.api`
(`recompute_all_tests.rs`).

#### Suppressing with the dependents

A suppressed feature leaves the features that use it active, and they
fail: a cut whose body no longer exists at that point of the timeline.
`{"cmd": "suppress_feature", "uid": "F2", "dependents": true}` suppresses
the feature and every active feature the `dependents` query lists for it
(those that refer to it, directly or through others), in one undo step,
`Suppress Extrude1 and the features that use it` (`Suppress Extrude1` when
none was active). Its result `suppressed` lists the features whose
suppression changed, in timeline order; an empty list changed nothing and
adds no undo step.

- A dependent whose suppression follows a condition (`expression`) is
  left to its condition; the feature's own condition is removed, as
  `suppress_feature` without `dependents` removes it.
- Dependents that were suppressed already stay so and are not listed.
- `dependents` is refused with `suppressed: false` and with `expression`:
  nothing records which features a suppression with the dependents took,
  so they are brought back one by one, or by Undo.
- Without `dependents` (or with `false`) only the feature changes, and
  the result is empty.

The application's timeline asks about the dependents when Suppress
Features meets active ones (app/COMMANDS.md, the timeline's context menu).
Test: `core.model.api` (`suppress_dependents_2314_tests.rs`).

#### Feature names are not unique

Features may share a name: a sketch and the extrude made from it can both
be named `Holder` (`add_feature`, `sketch.create` and `rename_feature`
take a name in use; an empty name is refused). Default names
(`Extrude3`) skip the names in use. The model's own references,
the timeline and the application go by uid; other names are unique
(bodies, components, parameters, annotations, drawings).

A field that takes a feature by uid or name (a script's `feature` and
`sketch` expectations, `export_sketch`'s `sketch`, the `joint` of
`drive_joint` (also previewed), `add_motion_link`, `add_motion_study`,
`edit_motion_study`, `set_study_key` and `remove_study_key`, the
`profiles` query's `sketch`) reads it so:

- the uid of an existing feature is that feature;
- a name one feature has is that feature (a field of one kind then says
  when it is not of that kind: `Holder is not a joint`);
- a name several features have is refused with their uids and kinds,
  `Holder names several features: F1 (sketch), F2 (extrude); give the
  uid`, unless the field takes only one kind and exactly one of them is
  of that kind: a `sketch` field and one sketch named Holder find that
  sketch.

An import that names a feature after the item of the file keeps that
name, also one another feature has. A design file saves and opens
features of one name; only a version 1 file, whose features refer to
each other by name, needs each name once.

## Adding a feature mid-timeline

`add_feature` with `"after": "F12"` (a feature's uid) or `"index": 3`
(the number of features before the new one) inserts the feature there
instead of at the marker:

```json
{"cmd": "add_feature", "after": "F1", "def": {"type": "extrude",
 "profiles": [{"sketch": "F1", "region": "r{c1}"}],
 "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}
```

- One undo step (`Add Extrude2`) and one recompute: the features before
  the place come from the cache, the new one and those after it are
  evaluated.
- The marker stays after the feature it was after (it counts one more);
  features after it stay rolled back. The place must be at or before the
  marker: `index` past it, `after` a rolled-back feature are refused.
- The new feature may refer only to features before it, as
  `reorder_feature` requires; a refused insert (that, an unknown `after`,
  both `after` and `index`) leaves the document as it was. A feature that
  is added but fails is in the result's `failed_features` with `edited`.
- Not with a Face's inline rules (`sheet_face` with a `rules`
  definition); the preview takes neither field.

Tests: `core/model-tests/api/src/insert_feature_tests.rs` (mock kernel),
`tools/cli/mcp-results-test.cmake` (through MCP).

## Features that follow an operation change

An `edit_feature` that changes a feature's operation between modifying
bodies (Join, Cut, Intersect) and making them (New Body, New Bodies, New
Component, New Components), or between two of those that make them, takes
along the later features that
work only on the geometry the feature makes: a fillet on the extrude's
edges, a fillet on that fillet's faces, a sketch on one of its faces.

- **Join (Cut, Intersect) to New Body or New Component**: their references
  to the body the feature changed (`"body": "F4.b0"`) become the
  body that carries its geometry after the edit (`F8.b0`; with several, the one on
  which their names of the feature's faces and edges resolve), and for New
  Component they move into the component the feature makes. Their
  topological names stay as they are and resolve on that body.
- **New Body or New Component back to Join (Cut, Intersect)**: back onto
  the body the feature merges into (or cuts) after the edit, in the feature's own
  component, so that the component it made can go.
- **New Body and New Component edited into each other**: they move between
  the components, their body the same.
- **To or from [New Bodies and New
  Components](solid-features.md#new-bodies-and-new-components)**: where one
  body becomes those of its areas, or theirs one body, each goes to the body
  that has the faces and edges it names, and into that body's component. One
  that names whole bodies goes along when they end in one component; one
  that needs bodies of two components stays and reports it. The bodies'
  names, looks and materials go along too.

A later feature follows when it refers to the edited feature or to a
feature that already followed, and to nothing else once its references to
the old bodies are set aside. A feature that also names the old body's own
faces or edges (a fillet of an edge of the extrude and one of the block it
joined) stays where it is and reports the reference that went, with its
places; so does one that names only the old body (a Scale of
it) and one whose names of the feature's geometry resolve on none of the
bodies the feature makes after the edit (an edge that existed only by the join). A
feature of the made component that does not follow keeps the component:
the edit back to Join is then refused ("has features or
occurrences of its own"). The edit and the moves are one undo step.

The body each feature follows to is found by evaluating the edited feature
with the features before it (from the cache; the features after it are not
evaluated for that). The `timeline` query gives a feature that makes a
component its `made_component` (several of New Components:
`made_components`, and the timeline marks it in the colour of the component
it is in), and the timeline marks it in that
component's colour (the features that followed are in the component,
`component`), at once after the edit.

Code: `core/model/src/document/operation_follow.rs`
(`Document::operation_follow`, `DocState::follow_operation`), called from
`Document::edit_feature_keeping` through
`DocState::edit_feature_following`. Tests: `core.model.assembly`
(`core/model-tests/assembly/src/operation_follow_tests.rs`: New Component,
New Body and back, undo, mixed references stay, a feature of the made
component that keeps it) and `cli.extrude_new_component_fillets_reported` (the
reported design under `MITCAD_MITCAD_REPORTED`, skipped without it).

## Copied features keep their names

A component copied with its history gives each copied feature its
source's name as it is, a chosen name (`ex_cut_dovetail`) and a generated
one (`Extrude3`) alike: a feature's name carries no mark of having been
chosen, so the copier takes it verbatim instead of numbering the copy
afresh. This holds for every caller of the shared history copier:
`paste_new`, `make_unique`, `insert_component` and Insert from Library
with `"link": false` (a design copied with its history), and the imports'
component copies (`add_component_copy`, `fill_component_copy`). Convert
to Features (`convert_derived_part`) copies the same way.

- The copy's features have new uids; the references among them
  (profiles, bodies, topological names, joints, expressions, their own
  parameters) are remapped.
- Names may be shared: a copy's feature and its source, or
  a feature of the destination with the same name. A command or query
  that takes a feature by name refuses a name several features have,
  listing their uids (`feature_by_text`); the uid finds the one meant.
- Renaming a copy's feature changes only that feature.
- **Bodies keep the names given to them**, in every copied component. A
  generated `Body<n>` is not such a name: that body gets a generated one of
  this design. Names are unique within a component, so a copy in a
  component of its own keeps them all; where the component copied into has
  a body of that name, the copy's is numbered (`Louver (2)`). A name given
  by a formula ([Names by formulas](#names-by-formulas)) keeps the formula,
  reading the parameters under the names they have here (`Width_1`), a
  component's when the copy got the component's own name.
- **The pieces of a split body** keep their ids: a feature's memory of the
  pieces it left (`split_pieces`) is copied with the bodies it names
  mapped, so that names, looks, materials and later features stay on the
  same piece.
- **Sketch blocks** the copied sketches use come from another design with
  the blocks they hold, as a paste brings them ([Sketch
  blocks](sketch-geometry.md#sketch-blocks)): a block equal to one here is
  that block, any other gets a free number and name.
- **What is drawn or written on the copied components** is copied too, seen
  at the copy's placement: image references, decals, annotations (a datum
  label whose letter is in use gets the next free one, and the copied
  frames follow it), mass overrides, construction sets (none of them
  active) and timeline groups, each under a free name. One that leads out
  of the copied component is not copied; of a set or a group that also
  holds something outside it, the copy has the copied members (`Start (2)`
  with two of the three features of `Start`). `make_unique` copies the names,
  pieces, sets and groups; the images, decals, annotations and mass
  overrides at its occurrence stay the items they are and follow it. A copy
  of bodies only (below) keeps the bodies' names, their formulas and the
  mass overrides; what is drawn on its faces stays with the original.
- Other names: `copy_occurrence` (Paste) places the same definition and
  copies nothing; components are named with a number (`Part (1)`), an
  Envelope's body after its feature (`Envelope1 (2)` when a body already
  has that name); the mount frames of an inserted part
  are named `mount:<name>` apart from the frames already there; Save
  Component as Design keeps the source's names; a copy of bodies only (a
  component made from bodies, a linked one) is a base feature with a
  generated name.
- Tests: `core/model-tests/assembly/src/copied_names_3831_tests.rs`
  (Paste New of a component with renamed and generated feature names, a
  nested component and a destination feature of the same name: the
  Timeline's names, new uids, remapped profiles, every feature
  evaluating, a rename of the copy's feature, shared-name lookups, save
  and reopen; Paste sharing the definition and Make Unique; a design
  inserted as a copy) and `paste_new_copies_the_component_with_its_history`
  in `component_tests.rs`; `copy_keeps_6935_tests.rs` beside them (names,
  a formula, pieces in another order, nested blocks, the drawn items, sets
  and groups through an insert, Paste New and Make Unique, chosen parts)
  and `core/model/src/document/copy/fates_tests.rs` (every field of the
  design is copied, left behind on purpose or not a component's).

## Names by formulas

A component's or a body's name can be the value of a text formula of the
design's parameters and tables, such as
`'Panel ' & Width` (*Panel 600 mm*) or `concat(Wood; ' top')`; the
Browser's Rename gives it with its fx button.

- `rename_component` and `rename_body` take `formula` instead of `name`
  (both at once are refused). The formula's text value, without the
  spaces around it, is the name; it is refused when it cannot be
  evaluated (an unknown name, a number, a syntax error), when it is empty,
  or when another component has it (a body: another body of its
  component). One undo step, the same label as a rename (`Rename Plate to
  Panel 600 mm`, `Rename Body to Oak top`). A component named by a formula
  does not rename its only default-named body with it: only a literal
  rename does that. The answer has `name`, the name given.
- The name follows the formula in the undo step of every edit that
  changes its value: a parameter's value, a configuration applied, a
  closed table's row, a table edit. When the value cannot be the name
  then (it cannot be evaluated, it is empty or another's), the name stays
  as it was; it follows again once it can. A parameter or a table renamed
  is renamed in the formula too. A parameter the formula uses is not
  deleted (`parameter Wood is used by the name of the component Panel
  Oak`); a feature's own one stays as a user parameter when the feature is
  deleted, unless the named component or body goes with it.
- A literal `name` takes the formula off, also the same name typed over
  it. Undo and redo restore names and formulas together.
- The `components` query's rows and the `bodies` query's rows have
  `name_formula`, `{"formula", "problem"}`, while the name has one:
  `problem` says why the name is not the formula's value now (null when
  it is), which Rename shows.
- Saved as `name_formulas` (`components` and `bodies`, formulas by uid;
  `core/model/src/file/mod.rs`); a design that has none saves none. The
  names are saved as they are, so a design opens with them. A script
  export names by the formulas after the parameters.
- Uids do not change: occurrences show the component's evaluated name
  with their numbers (`Panel 600 mm:1`), and references to the component
  and its bodies follow the same objects.
- Code: `core/model/src/document/name_formulas.rs`; the Browser's fx in
  the rename editor: `app/browser/BrowserPanel.cpp` (`BrowserDelegate::
  createEditor`) and `BrowserController::editNameFormula`.
- Tests: `core/model-tests/assembly/src/name_formulas_3861_tests.rs`
  (a component and a body named by formulas with a parameter and a text
  function, through parameter edits, configurations, undo and redo, save
  and reopen; refusals; a later conflict, blank or unevaluable value that
  keeps the name with its reason; literal renames; the script export).

## Discard History

A component's bodies as its timeline leaves them become bodies of one new
base feature and the features that made them are removed, in one undo
step (`Discard History of <name>`).

```json
{"cmd": "discard_history", "component": "Bracket"}
{"cmd": "discard_history", "flatten": true, "one_body_per_component": true}
{"query": "discard_history", "component": "C3", "flatten": false}
→ {"component": "C3", "name": "Bracket", "features": 4, "sketches": 1, "construction": 2,
   "assembly_features": 0, "suppressed": 0, "after_marker": 0, "new_bodies": 6,
   "kept_bodies": 1, "components": 0, "occurrences": 0, "sheet_bodies": 0,
   "build_parts": 0, "kept_components": 0,
   "lost": "Removed: features (4), sketches (1) and construction planes, axes and points (2). Bodies without history: made now (6), kept as they are (1).",
   "left_alone": null, "blocked": null}
```

| Command | Fields | Result |
|---|---|---|
| `discard_history` | `component` (uid or name; left out or empty: the root), `flatten` (default false), `one_body_per_component` (default false, with `flatten`) | the plan it carried out: the query's fields without `blocked`; one undo step `Discard History of <name>` |

| Query | Fields | Result |
|---|---|---|
| `discard_history` | as the command's | `component`, `name`, `features`, `sketches`, `construction`, `assembly_features`, `suppressed`, `after_marker`, `new_bodies`, `kept_bodies`, `components`, `occurrences`, `sheet_bodies`, `build_parts`, `kept_components` (counts), `lost` (what goes, in words), `left_alone` (in words, or null), `blocked` (why the command cannot run, in words, or null); changes nothing |

- `component`: by uid or name; left out or empty: the root (the design).
  The command answers the plan it carried out (the query's fields without
  `blocked`); the query changes nothing and answers `blocked` (why it
  cannot run, in words) instead of refusing.
- **Bodies.** Every body the component has at the timeline marker (solid,
  surface, mesh; hidden ones stay hidden) becomes a body of the new base
  feature, its id new (`<base>.b<n>`, not `replaces`), with its name,
  colour, appearance, material, visibility, print orientation (a piece of
  a split for the print bed: the one it took from the body that was split,
  as a direction), per-face appearances
  (renamed to the base feature's faces) and stored properties
  (`set_property` on the body: written as the new body's,
  the old body's entry removed; with Flatten every placement's new body
  gets the placed body's properties, and a compound body of several the
  first body's value where they hold the same set and key). The faces an
  appearance that follows a removed feature's faces paints
  (`set_feature_appearance`) get that appearance as per-face appearances
  of the new body, so they look the same; the link goes with its feature,
  and undo brings it back. A body of a
  base feature that no
  later feature changed (`body_last_features` is that base feature) keeps
  its base feature as it is (`kept_bodies`): an imported mesh is not
  copied. The base feature goes where the component's first removed
  feature was, or the feature that made the component (Flatten: or one that
  goes with it), before the marker.
- **Removed:** the component's sketches, construction planes, axes and
  points and modelling features, those after the marker and suppressed ones
  too (counted in `suppressed` and `after_marker`: that work is lost). Its
  parameters stay as user parameters. A component made by another
  component's new-component operation loses that feature; one made by
  Create Components from Bodies has it take its bodies out of the design
  (as Replace with a Link does); bodies its body transfers moved in from
  outside leave the design where they came from. With Flatten so do the
  bodies that a component inside, which goes, took in from outside, and a
  new-component operation outside that made such a component goes with it. A
  feature that stands
  before the component had such a body (a Combine of the design with Keep
  Tools) goes on reading the old body, and what made or changed the body
  there stays; what stands after it is re-pointed to the new body, also
  what is on a face the body had before it came in. A body transfer or a
  Create Components from Bodies that is suppressed, failed or after the
  marker brought no body in: it is removed and the body stays where it is.
- **Kept and re-pointed** to the new bodies' faces, edges and vertices:
  the component's joints, as-built joints, joint origins, rigid groups,
  assembly constraints, motion links, patterns of components, Pattern at
  Points, Move/Copy and Capture Position of occurrences, with the sketches
  and construction geometry they stand on; other components' features
  (joints, sketches and construction geometry on its faces, body links
  re-keyed), annotations, comments, selection sets, decals, print plate
  items, contact sets, drawing picks with the hatch choices and the links
  between views, image references, gravity, the CAM's picks, mass overrides,
  View › Show per occurrence, Isolate, Display States, analyses, explode
  views and simulation studies ([Component links in copies and
  moves](assemblies.md#component-links-in-copies-and-moves)).
  A face, an edge or a vertex named with its body is that body's own on the
  new one: both halves of a split body have a cut face of the same name, and
  a body joined with a sheet metal body (a Combine with `keep_tools`) has
  faces with the names of the sheet's. The sheet metal body stays, and its
  faces keep their names. A sketch may name a face, an edge or a vertex
  without a body: it is of the body that the sketch found it on, where it
  stands on the timeline. On a sheet metal body that stays, the sketch stays
  too, also where the sheet was made outside and came in with *Create
  Components from Bodies* or a body transfer; on a body that becomes a new one
  it follows to that.
  One named on a body that a feature of another component made from such a
  body (a Derive's copy, a Combine's result) gets the name that its face
  has there afterwards. What that body keeps for its faces (appearances and
  their expressions, filament materials, the print bed face, the faces of
  its print appearance) stays on the same faces.
- **Left alone:** linked and library components (refused: *a linked
  component is left alone: …*), BUILD parts (a derived component, a bound
  length, an edge frame, a frame plate: `build_parts`) and sheet metal bodies
  (`sheet_bodies`), with every feature they need and every feature that
  sets them; `left_alone` says it in words. A sketch that a member of the
  design has its section from stays too
  ([A sketch's region as a profile's section](build.md#a-sketchs-region-as-a-profiles-section)).
- **Refused** for a component made by combining bodies outside it, when
  features of it made bodies other components hold now (Create Components
  from Bodies, a new-component operation or a body transfer; Flatten takes
  in those placed inside it), when features of other components make or
  change its bodies once they are its own (what they did before Create
  Components from Bodies or a body transfer first brought the body in does
  not count; Flatten: bodies of the components inside, where they cannot
  change the new ones instead, below) or use them up and cannot use the new
  ones up, when a cut across components could not name afterwards what it
  named (both below), when a feature outside only reads a body that was
  changed or moved after it, or an assembly feature that the component keeps
  one that was changed after it, or (`flatten`) a feature of its sheet metal
  bodies or BUILD parts a body inside that was changed or moved after it (all
  below), when a component
  outside is the mirror image of one that `flatten` takes away (a `derive`
  with `from_component`), when a feature that stays names a body that a
  feature that goes used up after it (with `flatten` or without, in a hidden
  component too), and when there is no history to discard.
- **Bodies used up outside.** A body that a feature of another component
  uses up (the tool of a Combine without `keep_tools`) is not there at the
  marker, but that feature needs it: it becomes a new body as it was before
  the feature, which uses the new one up (counted in `new_bodies`). With
  `flatten` a body of a component inside too, also in a hidden occurrence,
  by the rules for a feature that changes one (below).
- **Bodies read outside.** A feature of another component that only reads a
  body (the tool of a Combine with `keep_tools`, a Derive, a sketch or a joint
  on its face) reads the new body, which is as the body is at the marker.
  Refused where that is another one than it read: a later feature changed the
  body, or (`flatten`) moved the component inside that it is in. A sketch,
  construction geometry, a joint and what else places components read only the
  faces, edges and vertices they name: a later change elsewhere on the body is
  no matter while these are as they were (for construction geometry the
  surface of a face, for the others its outline too). A component inside that
  was moved after a joint is no matter where the joint holds.
  The same holds, without `flatten`, for the joints, joint origins, constraint
  sets, moves of occurrences and patterns of components that the component
  itself keeps, on faces, edges and vertices of its own bodies. With `flatten`
  it holds for the features that its sheet metal bodies and BUILD parts are
  built from: a Combine with `keep_tools` that cuts a sheet metal body with a
  component placed inside reads that component's new body.
- **Components that stay placed** (`flatten`: a linked one, for one) are where
  they are now from the start, as the moves of them that the component had go.
  Refused where a feature that stays, of the component, outside it or in
  another such component, used a body of one before a move of it, or used it
  up: its result would change. So it is for a feature in one that was moved itself and that
  uses something that did not go along, and for a cut across components that
  cut one, or names it, before the move (not where the cut machines the
  occurrence, which keeps where the cut lies on it). An automatic cut that did
  not reach one that was moved since has it `excluded`.
- **Cuts across components** (`cut_scope`) that stay name afterwards what
  they named: with `flatten`, an excluded component's new bodies are
  `excluded_bodies` of the flattened one, and an explicit scope that included
  it includes the flattened one without its other bodies. An automatic scope
  leaves out the new bodies of what it left alone (a component placed more
  than once, linked or moving through joints), and every cut those of bodies
  made, changed or moved after it. A component that stays placed and that an
  automatic scope would find only now (its other placement was inside, or its
  joints were) is `excluded` there. Refused where a cut that builds would have
  nothing left of what it names, or where only some of the bodies that
  become one (`one_body_per_component`) are named. Refused too where an
  explicit cut machines one placement of a component ([Assembly
  cuts](assemblies.md#assembly-cuts)) that `flatten` would leave placed only
  once, its others being inside: the cut would then change the component's own
  bodies, and what names the machined pieces would lose them. A placement that
  such a cut includes but does not reach is no longer included.
- **Hidden components** (`flatten`). An occurrence that is hidden, or in a
  hidden one, goes with its bodies. A body there that a feature that stays
  names becomes a new body all the same, hidden (counted in `new_bodies`),
  and the feature follows to it: the tool of a Combine with `keep_tools`, a
  derived body, a face with a sketch, construction geometry or a joint on it.
  Only the targets of a cut's `cut_scope` keep none.
- **`flatten`:** the bodies of every visible occurrence inside the
  component (at its first placement in the design), placed as they are now
  (the evaluated placements; rigid moves by location, `Kernel::move_shape`),
  become bodies of the new base feature, each named `<occurrence> <body>`
  (`Bolt:3 Body1`). The occurrences placed in it go, and the components
  only they placed with their features (`occurrences`, `components`); its
  joints, rigid groups and patterns of components go
  (`assembly_features`). Linked, library and BUILD components, those with
  sheet metal bodies and those with a sketch that a member has its section
  from stay placed where they are, directly in the
  component (re-parented from deeper down, out of their patterns:
  `kept_components`, one for each placement). One in a sub-assembly that
  the component holds several times stays at each of them: the first is the
  occurrence it was, the others are new occurrences with its properties,
  its Show When and its joint values there. A sub-assembly placed outside
  the component too keeps its own there. One in a hidden occurrence is
  hidden afterwards. A body's material that a component inside gave it is
  written as its own, and so is the appearance chosen with it
  (`set_component_material`'s `appearance_id`) when the body has none of
  its own; a body without an appearance keeps the colour its import gave
  it. References through a flattened placement follow
  that placement's new body: an occurrence path and the body, face, edge
  and vertex names held with it (in one JSON object or list, or a link's
  `source`) are read together; the path ends at the component's
  occurrence. A feature with picks in several places (`from` with
  `from_occurrence` and `to` with `to_occurrence`, the two bodies of a
  Mortise and Tenon or a wood joint) has each pick follow by the path of its
  own. A feature outside that changed a body inside (a Mortise and Tenon of
  the design) stays and changes the new body, which is the body as it was
  before that feature, so its result is in the design once. Refused, as for
  the component's own bodies, where it cannot: a cut across components
  (`cut_scope`), a feature that made the body in the component, one that names a
  sketch or construction geometry that goes, a component changed or moved inside
  after that feature or placed outside the component too, and, with
  `one_body_per_component`, a body that
  would become one with others.
  `one_body_per_component`: each placement's bodies of one kind
  (solids, surfaces, meshes) become one compound body named after the
  placement. It has the first body's appearance, and the faces of the
  bodies that look different get theirs as per-face appearances; when one
  of the bodies has no appearance, neither has the compound body, and the
  faces of all the others get theirs.

Code: `core/model-commands/src/document/discard_history.rs`
(`Document::discard_history`, `Document::discard_history_plan`,
`DiscardHistoryPlan`), `core/model-api/src/discard_history.rs`; the
re-pointing reuses Replace with a Link's renames
(`save_component.rs`: `Renames`, `relink`, `edit_def`) and
`DocState::follow`. Tests:
`core/model-tests/assembly/src/discard_history_3720_tests.rs` (a mesh
cut by two planes and combined with a block, a joint and another
component's sketch on its face, undo; a linked component left alone and
kept placed by Flatten; Flatten of two levels with a pattern of 3; a
body's properties after Discard History and Flatten, and after Undo; the
material and the look of bodies Flatten takes from a component inside; both
points of a move and both bodies of a wood joint, each by its own path, the
joint made once; the changes from outside that are refused; the cuts of the
design that leave the new bodies alone; the tool a Combine uses up; the
bodies of hidden components that features outside name; a cut that machines a
component placed once afterwards; the features outside that read a body before a
change or a move of it, also of a component that stays placed; what such a
component uses, moved along with it or not; a cut of the design and such a
component moved after it; a joint of the component on its own body's face,
moved after it or not),
`flatten_twice_6654_tests.rs` beside it (a linked component in a
sub-assembly placed twice, and outside too),
`split_halves_7689_tests.rs` (what is on the cut face of a split body's
second half, and of a derived copy of it and a body joined with it, with the
copy's paint and print bed face, also after Replace with a Link;
`cli.made_body_names` has a body joined with both halves on the geometry
kernel),
`came_in_bodies_7787_tests.rs` (a component made from a body of the design,
and one that a body transfer brought it into, also inside a flattened
component and with Replace with a Link; a face, named without its body, of a
sheet metal body that came in, and of one joined with it) and
`core/model-tests/joints/src/flatten_flexible_6654_tests.rs` (a flexible
one); `cli.flatten_sheet_cut_by_parts` on the geometry kernel: a sheet metal
body cut by components inside, one moved after the cut or none, beside a block
that has the sheet's faces, with a sketch of the design on the same face of
each, and with sketches that name the face without a body.

## Auto Fix

A feature whose stored reference is no longer found exactly is computed
with what the model found instead and keeps a warning naming both: a
region `found as` another region or the sum of several ([Profile
references after a sketch change](sketch-projections.md#profile-references-after-a-sketch-change)),
a face, edge or vertex a sketch change renamed ([Names after a
sketch change](#names-after-a-sketch-change)).
The definition keeps the old reference, so the warning stays. Auto Fix
(`core/model-commands/src/document/auto_fix.rs`, `api/auto_fix.rs`)
writes into the definitions what the model found and used, so that the
bodies stay as they are and the warnings go:

| Command | Fields | Result |
|---|---|---|
| `auto_fix` | `features`: uids (a selection, a timeline group's members); all features when left out or empty; `shared` (`parameter` or `own`): what a thread's fit does with a named parameter other places use | `warnings` (the reference problems and the thread fit warnings of those features before), `fixed` (those gone after), `changed` and `followed` (the features whose definitions changed; `followed` those not asked for), `left` (each problem left: `feature`, `name`, `message`, `advice`), `fitted` (each face fitted to its thread: `thread`, `name`, `face`, `diameter`, `needed`, `internal`, `source`, `source_name`, `parameter`, `named`, `old` and `new` expression, `others`, `message`), `choices` (the named parameters a fit left for a choice: `feature`, `parameter`, `others`), `filament_faces` (with every feature: the [filament changes at faces](printing.md#filament-changes-at-planes-and-faces) an edit renamed, written with the names found), `label` (the undo step's name, null when nothing changed) and `message`: `Auto Fix: 2 of 3 warnings fixed; Hole1: the body has no edge E{…}, pick it again` |

- **What it writes** is read from the warnings themselves, which name the
  stored reference and exactly what the computation used: `face F2:side(c1[c4,c2])
  found as F2:side(c1[c4,c9]) after a change in Sketch1` replaces the name
  wherever the definition holds it (a face, the faces of an edge or a
  vertex, a plane or a sketch on the face, a projection). `region r{…}
  found as r{…} + r{…} after a change in Sketch1` gives a reference in a
  list of `profiles` every region it was found as, at its place and in
  that order, each once (a region the list has later moves up); a region
  reference elsewhere (a loft section, a sheet's panel slot) takes the
  main region, the first one named, which is the one the computation used
  there. Only references of the sketch the warning names are changed.
- **The result stays.** The fixed definition finds every reference
  exactly and builds the same bodies (the same regions, faces and edges).
  The faces made from a region now carry its new key (`F2:end(r{…})`
  instead of the old one): a later feature that named them finds them
  again with a warning of its own, and Auto Fix fixes that too in the same
  step (`followed`; the message ends `also updated: Shell1`).
- **Checked before it is taken.** Each feature's fix is computed first,
  in timeline order. It is not taken, and its warnings stay with the
  reason in `left`, when it would make a feature that built fail
  (`fixing it would make Fillet2 fail`), when the warning would stay, when
  the definition does not hold the reference (`the definition does not
  hold the reference`) or when the feature's component cannot be changed
  (a linked component).
- **Not fixable:** a reference that is gone (`the body has no edge E{…}`,
  `edge E{…} no longer exists after Chamfer1`, `Sketch1 has no profile
  r{…}`) or ambiguous (`F2:side(…) is ambiguous after a sketch change: …`,
  or `after an earlier change`):
  the feature fails and nothing is changed; `left` names it with `pick it
  again` or `pick one of them again`. Other warnings (a fillet built as
  rings) are not references and are neither counted nor changed.
- **A thread whose face does not fit it** ([Fitting the face
  to the thread](holes-machine-elements.md#fitting-the-face-to-the-thread)): after the
  references, the value or dimension that sets the face's diameter is
  changed to the thread's crest diameter, checked the same way; `fitted`
  names what was changed from what to what, and the message says it in
  words: `Auto Fix: 1 of 1 warning fixed; Thread2: the hole fitted to the
  thread: Sketch2's dimension 72/2 is now 73.835/2`. A face nothing Auto
  Fix can change sets is left with `change the hole by hand (<why>)`; a
  fit that would change a named parameter other places use is left
  without `shared` (`choices`).
- **A coil's face that may be another than the one picked** (a design saved
  while a coil's sides were whole faces,
  [`unsure_names`](sweeps-surfaces.md#coil)): what the computation used is kept,
  the bodies stay as they are and the warning goes. Only the coil's list
  changes, not the feature's definition.
- **One undo step:** `Auto Fix Extrude8` for one feature, `Auto Fix
  <group>` when the features are a timeline group's, else `Auto Fix 3
  Features`. Nothing fixed: no step. A cancelled computation (P7) changes
  nothing.
- The `timeline` query gives a feature whose warnings Auto Fix can write
  `auto_fix`: how many (left out when none); the application offers Auto
  Fix then. A thread whose fit would change a named parameter other
  places use also has `auto_fix_choices` (`parameter`, `others`): the
  application asks which way first.

Tests: `core/model-tests/features-patterns/src/auto_fix_tests.rs` (a region
found as another and as the sum of two, a renamed face, a face renamed by
the fix followed in a later feature, a face whole again, an edge on a
renumbered piece, an ambiguous reference left with its
error; the definitions, the bodies, the warnings and undo),
`document::auto_fix::tests` (the warnings read, the lists of profiles,
names replaced).

## Failed features in command results

A feature that fails does not reject a command: the command
is applied and the feature is skipped. So that a client can tell "the
feature this command made fails" from "a feature elsewhere fails", a
command's result has, when any feature is in error after it,
`"failed_features"`: every failed feature in timeline order, each

- `uid`, `name`, `error` (the feature's error for agents: with its
  topological names, ids and coordinates);
- `message`: what a person reads of it, without those, when it differs
  from `error`; `places`: the faces, edges, vertices and points it is
  about, when it has any ([Errors: message, places and
  detail](#errors-message-places-and-detail));
- `edited`: the command added the feature or edited it: its definition,
  suppression or component changed, or it is the `uid` of
  `edit_feature`, `suppress_feature` or `reorder_feature` or the `sketch`
  of a sketch command (an edit of a dimension's value changes no
  definition);
- `new`: it did not fail before the command (also a later feature this
  command broke, for example through a parameter, with `edited` false).

```json
{"changed": ["d4"], "recomputed": 1, "error": "Fillet1: fillet failed",
 "failed_features": [{"uid": "F3", "name": "Fillet1", "error": "fillet failed",
                      "edited": false, "new": true}]}
```

Without failed features the field is left out. `error` is the first
failed feature; `error_notice` beside it is that failure as a
person reads it (`level`, `message` "Fillet1: …" without names, ids or
coordinates, `target`, `places`), which the application's status line
shows. The MCP server's `model_command` is an error
only when one of these is `edited` and lists them at the top level
([docs/mcp.md](../../../../docs/mcp.md)). Its `error` text then says that
the feature stays in the timeline and how to remove it:
`F57 (Fillet3) was added but failed: fillet failed. It stays in the
timeline; edit it, or remove it with undo or delete_feature` ("was changed"
for an edit; an array's entry is named, `commands[1]: …`).

Tests: `core/model-tests/api/src/failed_features_tests.rs` (mock kernel),
`core/mcp/src/tests.rs`, `tools/cli/mcp-results-test.cmake`.

## Queries

`{"query": "<name>", …}`; the result is JSON. Bodies are those at the
timeline marker.

| Query | Fields | Result |
|---|---|---|
| `document` | | `features`, `marker`, `bodies` (count), `undo`, `redo` (labels or null), `redo_revision` (the revision of the state Redo brings back, which no other state had, or null), `undo_depth`, `pose_undo` and `pose_redo` (a drag's pose that comes first, only while there is one: [The history of drag poses](assemblies.md#the-history-of-drag-poses)), `units` {`length`, `angle`, `length_display` ([Fractional inch display and input](#fractional-inch-display-and-input)), `sketch_length_decimals` (the places of sketch lengths in the design's unit), `sketch_length_decimals_by_unit` (the places of every length unit by its symbol, 4 for one without a choice), `sketch_length_trim`, `sketch_angle_decimals`, `sketch_angle_trim` (`set_units`)}, `warnings` (what loading the file changed, such as renamed parameters), `revision`, `modified` (not the state last marked saved), `names_replaced` (true, only while the design is modified by nothing but its opening: [`mark_saved`](documents.md#undo-revisions-and-the-saved-state)), `display` {`origin`, `isolated`}, `export_on_save` (the formats a save writes too, only while any is ticked: [Export on Save](import-export.md#export-on-save)); with components `components`, `occurrences` (counts), `active_component` |
| `timeline` | | `marker`, `entries` and `marker_entries` (when any: when components were made and copied, [When components were made and copied](assemblies.md#when-components-were-made-and-copied)), `groups` (when any: `name`, `features` in timeline order, `folded` true for one the timeline shows folded at first, a frame along sketch lines' ([A frame along sketch lines](build.md#a-frame-along-sketch-lines))) and `features`: `uid`, `name`, `type`, `suppressed`, `status` (`ok`, `warning`, `error`, `suppressed`, `rolled_back`, `pending` before the first recompute), `error` (only the error of a failed feature; null otherwise), `level` (`error`, `warning`, `info` for an import note alone, or null), `acknowledged` (true for a warning the user acknowledged, left out otherwise; see [Acknowledged warnings](app-and-agents.md#acknowledged-warnings)) and `notices` (when any: the error, the warnings and the import note with their levels; see [Notices](#notices)), `import` (what the importer said about it, when it did: a fallback, a partial item, a placeholder; see [The import's outcomes on the timeline](import-export.md#the-imports-outcomes-on-the-timeline)), `component` (when not the root), `made_component` (for a feature that makes a component, a new-component operation or Component from Bodies: that component, which its bodies are in; the timeline marks the feature in its colour; see [Features that follow an operation change](#features-that-follow-an-operation-change)), `made_components` (all the components the feature makes, a list also of one; `made_component` is left out when there are several, [New Bodies and New Components](solid-features.md#new-bodies-and-new-components)), for a sketch before the marker `dof` (0 when fully constrained) and `project_again` (how many of its linked projections [Project Again](sketch-projections.md#project-again) repairs; left out when none), for a sketch or construction feature `visible` and `visible_set` (its light bulb was set) and `folder` (when [in one](app-and-agents.md#folders-of-sketches-and-construction)), for a feature that uses sketches `sketches` (their uids in timeline order: profiles, paths, guides, curves or points it refers to, also while it is suppressed or after the marker; the browser lists the feature under each), for a [curve feature](sketch-3d.md#curve-features) `curve_feature` (true; left out otherwise) |
| `feature` | `uid`, `brief` (optional, false: a sketch's `def` without what it draws, see [A sketch's brief definition](#a-sketchs-brief-definition); a base feature's without its bodies' geometry data and control cages, see [A base feature's brief definition](#a-base-features-brief-definition)) | `uid`, `name`, `type`, `suppressed`, `status`, `error` (only a failure), `level`, `notices` (when any), `visible`, `visible_set`, `folder` (a sketch's or construction feature's, when [in one](app-and-agents.md#folders-of-sketches-and-construction)), `warnings` (when any; also as notices), `import` (the import note, when any), `missing_profiles` (when any: the `profiles` references of its definition that no region of their sketch shares a curve with any more, `{"sketch", "region"}`; an edit panel leaves them out), `def` (parameters by name) |
| `parameters` | | `name`, `expression`, `unit` (`""` for unitless), `value` (mm or rad), `text` (the value in its unit, `"12.5 mm"`), `number_text` (the same without the unit, `"12.5"`; a text parameter's text), `shown_expression` (the expression as the parameters table shows it: the number alone when the expression is one literal in the parameter's own unit, `"10"` for `10 mm` in a millimeter parameter, else the expression as written), `comment`, `kind` (`user`, `model`, `reference`: a driven dimension's, read-only, `linked`: a linked skeleton's, read-only), `owner` (the feature of a model or reference parameter), `dependencies` (names its expression and its limits use), `favorite` and `published`, `type`, and when set `published_own`, `type_set`, the form fields, `overridden` ([Parameter forms](parameters.md#typed-parameters-and-parameter-forms)), `group` (a user parameter's group, only when it is in one; [Parameter groups](parameters.md#parameter-groups)); for a user parameter something uses `used_by` (what keeps `delete_parameter` from deleting it, in words: features, bindings, CAM setups and operations, `a sketch dimension of the drawing <name>` and `a dimensional constraint of the drawing <name>` (of a component's drawing with ` in <component>`), `the rule <name>`, `the configurations`, and the parameters whose expressions use it, a feature's as `d1 of the feature Extrude1`); with limits also `limits`, `unclamped`, `unclamped_text`, `unclamped_number_text` (without the unit), `limited`, `limit_message`, `limit_references`, and `intrinsic` for a feature's own limits ([Parameter limits](parameters.md#parameter-limits)); for a driven dimension of a linked projection of a linked design's circle or arc `source_parameter` and `source_component` (the parameter that drives that curve there and the linked component's name; [Linked parameter of a driven dimension](linked-designs.md#linked-parameter-of-a-driven-dimension)); for a `linked` one `source_parameter`, `source_component` and `source_gone`, and `group` under the component's name ([A linked skeleton's parameters](linked-designs.md#a-linked-skeletons-parameters)) |
| `parameter_groups` | | `groups`: every group of user parameters, a parent before its subgroups, in the order they were made: `path`, `name` (its own), `parent` (`""` at the top), `parameters` (the names in it, not in its subgroups), its form fields ([Parameter groups](parameters.md#parameter-groups)); `order`: the top level's |
| `form` | none: the design's own form; or `values` alone: the design's own form with these values tried, as the `configure` command takes them (`null`: the formula back); or `component` (or `occurrence`): an inserted component's, with optional `parameters` (values to try, as `set_component_parameters` takes them; null: the row's value) and `config` (a row of its source to try instead of its own); or `library` and `values` (as `insert_component`'s `parameters`): a library part's before it is inserted ([Options of inserted components](parameters.md#options-of-inserted-components)) | the design's form: `fields`, `sections`, `rows`, `row`, `problems` ([Parameter forms](parameters.md#typed-parameters-and-parameter-forms)); with `values` the form they would give, with the cascade's `moves` and `refused` (the rule that refuses them, or null) as `configure` answers them, without computing the design; a component's: the source's form in the component's values, a bound field `driven` with `bound` and `parameter`, and `parameters`, `config`, `row`, `designation`, `error`, `variants`; a library part's: the form with `moves`, `refused`, `library`, `rev`, `component`. Nothing changes |
| `evaluate` | `expression`, `kind`: `length` (default), `angle` or `unitless`; `parameter` (optional, [Parameter limits](parameters.md#parameter-limits)) | `value` (mm or rad), `text` (in the document's unit, `"40 mm"`), `references` (parameter names used), `expression` (with decimal points: `"d1 * 1,5"` gives `"d1 * 1.5"`); with `parameter` also `limited`, `limited_value`, `limited_text` |
| [appearances](app-and-agents.md#appearances) | | the library's and the document's appearances: its entry in [Appearances](app-and-agents.md#appearances) |
| `appearance_image` | `id`, `map` (`base_color` default, `normal`, `roughness`, `metalness`, `occlusion`) | an embedded image of an appearance's texture set: `data` (base64), `format`, `sha256` ([Textures](app-and-agents.md#textures), [Texture map sets](app-and-agents.md#texture-map-sets)) |
| `render_settings` | | the document's render settings, every section and field ([Render settings](app-and-agents.md#render-settings)) |
| `bodies` | `properties`, `volumes`, `versions`, `bbox`, `bbox_known` | `uid`, `name`, `component` (when not the root's), `visible`, `material`, `appearance`, `face_appearances` ([Appearances of faces](app-and-agents.md#appearances-of-faces)) (when set), `print_appearance` ([Print appearances](printing.md#print-appearances)) (when it has one), `kind` (`solid`, `sheet`: a surface body, faces or open shells without a closed solid, `mesh`, `empty`; for every body, by which the Browser draws a body's icon; none from a kernel that cannot tell), `mesh`: true for a mesh body ([Mesh bodies in surface operations](import-export.md#mesh-bodies-in-surface-operations)); with `"properties": true` also `volume`, `area`, `center`, `bbox` {`min`, `max`} (in the component's coordinates), `faces`, `edges` (counts); with `"volumes": true` only `volume` (cheaper); with `"versions": true` also `version`, the shape's version as 32 hexadecimal digits, which changes whenever the body's shape does (MCP's command results list the bodies a command changed); with `"bbox": true` also `bbox` without the other properties (the boxes in MCP's `changes`), measured beside each other, except for the bodies `bbox_known` names ({uid: version}) at their current versions (MCP's snapshot after a command measures only the bodies it added or changed) |
| `profiles` | `hashes`, `sketch` (optional: a sketch's uid or name, as [Feature names are not unique](#feature-names-are-not-unique) reads it; only that sketch's regions; a name or uid no sketch has is refused), `measures` (optional: each region's `area`, `center` and `box`; MCP asks for them), `point` (optional, `[u, v]` in sketch coordinates: only the region that holds it), `texts` (optional, false: which regions are the letters of a sketch text) | `sketch`, `sketch_name`, `component` (the sketch's component, `C0` for the root's; the profile commands take a region by themselves only of the active component), `region`, `consumed` (an extrude uses it), `face_bounded`: true when an implicit supporting-face boundary participates; `outline` (whether the region is in its sketch's outline set, false for a hole's disc; left out for a face-bounded region and for a sketch whose closed curves cross) and `curves_cross` (true on every region of a sketch whose closed curves cross, see [The outline set](sketch-projections.md#the-outline-set)); with `"hashes": true` also `hash` (16 hex digits of the region's geometry and sketch frame: the same while the profile's face would be the same); with `"measures": true` also `area` (mm², the outer loop less the holes, exact on its curves: lines, arcs, circles, ellipses, elliptical arcs and splines) and `center` (its centre of area, `[u, v]`, exact too) and `box` (`[[u, v], [u, v]]`, its least and greatest corner; a curved edge's from points along it); with `"texts": true` also `text_ink` (the ids of the texts, `["t5"]`, whose letters' strokes the region is or is a piece of) and `text_openings` (those in whose letters it is an opening), each left out when there is none and for a QR code, see [A whole sketch text as one profile](sketch-projections.md#a-whole-sketch-text-as-one-profile); `point` decides on the curves themselves (a point 1e-6 mm inside a curved edge is found), see [Exact profile measures](sketch-projections.md#exact-profile-measures) |
| `faces` | `body`; `geometry`, filters `surface`, `min_area`, `max_area`, `normal`, `normal_tolerance`, and `offset`, `limit` ([Faces and edges with geometry](#faces-and-edges-with-geometry)) | per face: `names`, `surface` (`plane`, `cylinder`, …), `area`; with `"geometry": true` also its surface's geometry and `bbox`; with a filter, `offset` or `limit` an object: `total`, `offset`, `faces` (each also with `index`) |
| `edges` | `body`; `geometry`, filters `curve`, `min_length`, `max_length`, `radius`, `between`, and `offset`, `limit` ([Faces and edges with geometry](#faces-and-edges-with-geometry)) | per edge: `name`, `curve` (`line`, `circle`, …), `length`; with `"geometry": true` also its curve's geometry and `bbox`; with a filter, `offset` or `limit` an object: `total`, `offset`, `edges` (each also with `index`) |
| `dependents` | `uid` | `dependents`: `uid`, `name` of the features that refer to it, directly or through others, in timeline order (what `delete_feature` with `dependents` deletes too); a cut-scope exclusion is no reference, so a cut that only excludes the feature's component or body is not listed; `cam` (left out when there is none): the CAM's nests, setups and operations that pick the feature or one of those, `{"cam_nest"\|"cam_setup"\|"cam_operation": id, name}`, an operation also with `setup` and `setup_name`: they stay when the features are deleted, without what they picked |
| `can_reorder` | `uid`, `index` | `ok`, and `error` (the reason `reorder_feature` would give) when not |
| `threads` | `cosmetic` (optional, false: only the cosmetic threads, the ones the view draws; a modelled thread is in the geometry, and its faces are not measured then); `linked` (optional, false: the cosmetic threads of linked bodies and library components instead of the design's own, [The threads of linked bodies](linked-designs.md#the-threads-of-linked-bodies)) with `bodies` (optional: of these bodies only) | threads on the bodies (thread features and tapped holes): `feature`, `name`, `body`, `face`, `standard`, `designation`, `class`, `right_handed`, `modeled`, `major_diameter`, `minor_diameter`, `pitch`, a multi-start thread's `starts` and `lead`, a tapped hole's thread along part of its wall its `depth` (mm from the hole's start: its offset and length, as the hole's callout gives it; the drawing sheet's hole callouts write it), and from the face `internal`, `radius`, `start`, `end` (points on the axis where the thread begins and ends; a cosmetic thread's end chamfers move them to where their cones meet the cylinder). A modelled thread whose crest lies on its face leaves pieces of the face between its grooves, and the face at the marker is measured. A modelled thread feature whose crest lies off its face (a class's diameters, a radial clearance) takes or covers all of the face along its part, leaving nothing of it (over the whole face) or only what lies outside the part, which does not show where the thread runs: it is listed with the face measured on the body before the feature, as long as the faces it made from it are on the body, and its end chamfers move `start` and `end` to where their cones meet the crest. A tapped hole's modelled thread whose crest lies off its wall (a radial clearance) is listed on the wall as the hole measured it before cutting the thread, as long as the thread's faces made from it are on the body. A tapped hole's cosmetic thread is listed on every copy of its wall too, whatever feature made the copy: a mirror or a pattern (of the hole, of faces or of bodies), a `move` with `copy` or a `derive` (so on a mirrored component's body too), through copies of copies (`F7:inst1(F3:hole0.wall)`): under the hole's `feature` with the copy's `body` and `face`, its size, class, hand and part as the hole's, measured on the copy's wall from the copy's start; a modelled one's copies are in the geometry and are not listed. A copy a pattern scales (a Size per Step's) is listed at the size it is built with: the size of the thread's series at or below its major diameter times the copy's factor (an M10 hole's copies at 90 %: M9x1.25, M8x1.25, M7x1), with that size's `designation`, diameters and `pitch`, a custom thread's major diameter times the factor at its pitch, named `<major>x<pitch>`; a thread with no size that small is not listed on that copy (the pattern makes no such copy of a hole). Copies that are not scaled are listed at the hole's size. Where a pattern steps the thread's length, its offset, its starts or a custom thread's major diameter or pitch for a copy of the hole, or a table pattern's row sets them, the copy is listed with those values, as its hole callout writes them. Every thread is listed where its body is after later moves and scales, at the size it has there ([The thread of a body scaled after it](#the-thread-of-a-body-scaled-after-it)). A cosmetic thread feature is listed on the copies of its faces the same way (`F6:inst1(F4:side(c1))`): under the thread's `feature` with the copy's `body` and `face`, its size, class, hand, part and end chamfers as the thread's, measured on the copy from the copy's own end, for the copies of a mirror or pattern (a table pattern too, but for a row that leaves the thread out) whose features include the thread (or a mirror or pattern that does), of a mirror or pattern of bodies or faces after the thread, and of a `move` with `copy` or a `derive` after it (so on a mirrored component's body too), through copies of copies; a copy made without the thread (its feature mirrored alone, the body mirrored, moved or derived before the thread) is listed under no thread. A cosmetic thread feature that a pattern or mirror repeats alone is listed on each face it puts the thread on, a face at the place of the thread's own moved there (another hole of an earlier pattern of the plain hole), under the thread's `feature` with that face's `body` and `face`, and on the copies of those that a later mirror or pattern of bodies or faces makes. A copy that a thread feature threads itself (a hole's wall's too) is listed under that feature only, and so are the copies made of it after that feature. Copies are listed in the order of their names |
| `thread_sizes` | `standard` (`iso_metric`, `unified`, `whitworth`, `npt`, `tyre_valve`, `forming_screw`, `trapezoidal`, `iso_taper`, `iso_parallel` or `custom`; all when left out) | `standards`, ISO metric first, then Unified, Whitworth (bolt sizes, then the pipe sizes `G 1/4`), NPT, tyre valve, forming screw and trapezoidal threads (`Tr8x1.5`, the preferred pitch first), ISO 7-1's taper threads (`R`, `Rc`) and its parallel internal ones (`Rp`, `"internal_only": true`: for holes only), and last `custom` (`"custom": true`, no sizes and no classes; its size is given): `standard`, `title` (the thread type's name), `default` (true for ISO metric), `sizes` (smallest first: `size` as the table names it, `10`, `1/4`, `#10`; `major_diameter` mm; `designations`, the coarse pitch or UNC first, each one `thread` and `hole` accept; `"pitch_required": true` where the standard has no coarse pitch, so that the size alone, `M65`, is no designation), `classes_external`, `classes_internal`, `default_class_external` (6g, 2A, Medium, Standard, 7e), `default_class_internal` (6H, 2B, Medium, Standard, 7H); a taper pipe thread's size also `tap_drill` (mm: the minor diameter of the internal thread its effective length into it, NPT's L2 and ISO 7-1's gauge length); a size whose designations name the side (ISO 7-1's taper threads) also `designations_external` (a shaft's: `R 1/4`) and `designations_internal` (a hole's: `Rc 1/4`) |
| `thread_chamfer` | `designation`, `standard` (`iso_metric` when left out), `internal` (false when left out); for `custom` `major` and `pitch` instead of `designation`, and optionally the `diameters` of [a profile of its own](holes-machine-elements.md#a-custom-threads-own-profile-diameters) | the size's default end chamfer ([thread](holes-machine-elements.md#thread)): `diameter` (mm, from the size table), `angle` (45, degrees to the axis) |
| `named_views` | | in the order added: `name`, `eye`, `target`, `up`, `perspective` (when true), `orthographic_faces` (when true), `height`, `display_state` (the [Display State](app-and-agents.md#display-states) the view brings, when set) |
| `recompute_times` | | the features the last recompute evaluated (cache hits left out), in timeline order: `uid`, `name`, `type`, `ms` (wall time of its evaluation); and `ms`, their sum |
| `changes_since_saved` | | `known` (the state last marked saved is on the undo or redo stack, or is this one), `steps`: oldest first, the labels of the undo steps made since (`Change d3`), or `Undo <label>` for those undone since, leaving out those that changed only what is isolated; empty when nothing else changed or not known (never saved, a step dropped by a new command after undo) |
| `report` | | `timeline` and `bodies` with properties; with components also `components` and `instances` (with properties) |

Other queries: `sketch` ([Sketch queries](sketch-geometry.md#sketch-queries)),
[analysis](construction-measure.md), [components](assemblies.md#component-commands-and-queries),
`dxf_info` ([DXF](import-export.md#dxf-into-sketches)), `cache` ([Caches](#caches)),
`tangent_chains` ([Tangent chains](#tangent-chains)), `placement_features`
([Features that insert, move or
join](#features-that-insert-move-or-join)), `discard_history`
([Discard History](#discard-history)), `feature_inputs` ([Feature
inputs](#feature-inputs)), `policy`, `policies`, `sketch_supports`
([Design policy](#design-policy)), `project_policy` ([A project's policy
and presets](#a-projects-policy-and-presets)), `measurements` and
`annotations`
([Measurement objects](construction-measure.md#measurement-objects), [Annotations](drawing-annotations.md#annotations)).

- `evaluate` reads the expression as a value slot of that kind does: a
  bare number takes the document's unit of the kind (`"90"` as an angle
  is 90 degrees); a result of the wrong dimensions, a syntax error or an
  unknown name rejects the query with the reason.
- `report` as text is `Document::report(false)` (what `mitcad-cli`
  prints).
- `mitcad-cli info <file> --timings` prints the slowest features after
  opening a design; the ctests `cli.perf_recompute` and
  `cli.perf_join_recompute` do so for generated models
  (`tools/cli/tests/perf_model.json`, `perf_join_pattern.json`: a pattern
  joined near bodies it does not touch). `mitcad-cli run <script>
  --timings` prints how long each step of a script took
  (`Document::run_script_timed`; `cli.perf_sketch_pattern_20` on
  `perf_sketch_pattern_20.json`). With `MITCAD_LOG_TIMING=1` each step
  also writes a line on standard error as it ends, `Timing script
  steps[i] <command>: <ms> ms, processor <ms> ms` (the processor time of
  all the process's threads during the step), after the `Timing
  evaluate` lines of the features it evaluated, and the script a line
  `Timing script steps: started` before its first step.
- For picking, C++ asks the shape directly: `Shape::name_of_edge`,
  `Shape::names_of_face` and `Shape::find_edges`
  (`geometry/include/mitcad/geometry/shape.hpp`).

### Faces and edges with geometry

The `faces` and `edges` queries tell where each face and edge is,
in the body's component's coordinates, mm and radians:

```json
{"query": "faces", "body": "F2.b0", "geometry": true, "surface": "cylinder",
 "max_area": 500, "offset": 0, "limit": 50}
{"query": "faces", "body": "F2.b0", "normal": [0, 0, 1], "normal_tolerance": 0.001}
{"query": "edges", "body": "F2.b0", "geometry": true, "curve": "circle", "min_length": 30}
```

- `"geometry": true` adds each item's geometry and its `bbox` {`min`,
  `max`} (the tight axis-aligned box; null for a face without geometry
  or a degenerate edge). A face on a plane has `origin` (the plane's
  point nearest to the model origin) and `normal` (out of the material);
  on a cylinder or a cone `origin` (the axis point nearest to the face's
  centre), `axis` (pointing along its largest component) and `radius` (a
  cone's at `origin`, with `half_angle`); on a sphere `center` and
  `radius`; on a torus `center`, `axis`, `major_radius` and
  `minor_radius`; on other surfaces (B-splines that lie on none of
  these) only the box. An edge has `start` and `end`; a circle or an arc also `center`,
  `radius` and `normal` (it runs counter-clockwise about the normal from
  `start` to `end`, the same point for a full circle).
- Filters: faces by `surface` (the type `surface` names), `min_area` and
  `max_area` (mm²), `normal` (planar faces whose outward normal is that
  direction, of any length, within `normal_tolerance` radians, default
  1e-6); edges by `curve`, `min_length` and `max_length` (mm). Edges
  also by `radius` (circles and arcs of that radius within 1e-4 mm) and
  `between` (one or two surface types, `["cylinder",
  "sphere"]`, the types of the two faces the edge lies between, in either
  order; one type: at least one of its faces of it). All given
  filters apply together.
- With a filter, `offset` or `limit` the answer is an object: `total`
  (the number of items that match), `offset`, and `faces` or `edges`, the
  matching items from `offset` on, at most `limit` of them, each with its
  `index` in the body's face or edge order. Without them it is the array
  of every item. `most` (a number) shortens only that plain list: a body
  with more items than it gives an object with the first `most` of them,
  `total`, `offset` and a `hint` that names the filters; one with no more
  gives the plain array. MCP adds `most` 40 to a query without a filter, so
  that a face list never fills an agent's context unasked. The way to a
  face that is known by its direction is the filter:
  `{"query": "faces", "body": "F2.b0", "normal": [0, 0, 1], "geometry": true}`.
  A large body (hundreds of faces of holes)
  is read in pages this way; a modelled thread's (thousands of turns,
  about 16 000 faces) must be over MCP, whose answer in one piece with
  geometry passes its 8 MiB response limit.
- A face stored as a B-spline, Bezier, revolution or extrusion surface
  that lies within 1e-6 mm of a plane, cylinder, cone, sphere or torus is
  that one, its `surface` type and geometry both, and an edge stored as a
  B-spline or Bezier curve within 1e-6 mm of a line or circle that one,
  as `Kernel::face_geometry` and `Kernel::edge_geometry`
  read a single face or edge
  ([construction geometry](construction-measure.md#construction_plane-construction_axis-construction_point)): the
  wall of a hole in a sheet body is a `cylinder`, its rims `circle`s, its
  flat walls `plane`s. So an MCP pick (`ui_select`, `ui_command`'s
  selection inputs) of such a face or edge without a `geometry` field,
  whose type the application reads from these queries, is taken as round.
  Only faces and edges stored as those types are tested
  (`Kernel::recognised_face_geometries` and
  `Kernel::recognised_edge_geometries`): all of them where a filter asks
  for the type (`surface`, `normal`, `curve`, `radius`, `between`'s
  faces), otherwise only the answer's page. A face found on none of the
  surfaces is known by its shape afterwards, so asking again about a body
  of many free-form faces is quick. A kernel that cannot read them
  leaves the stored types.
- `Kernel::face_geometries` and `Kernel::edge_geometries` describe the
  items in one pass; `Kernel::face_bounding_boxes` and
  `Kernel::edge_bounding_boxes` measure the boxes of the page's items
  only. Tests: `api::face_lists_tests`, `cli.face_geometry`
  (`tools/cli/tests/face_geometry.json`, a block with two holes on the
  OCCT kernel).

### Tangent chains

`{"query": "tangent_chains", "body": "F2.b0"}` gives the
tangent chains of a body at the timeline marker: what a pick takes with
Tangent Chain on, so that the application's hover can show it before the
click (`Kernel::tangent_chains`, `geometry/include/mitcad/geometry/tangent_chain.hpp`).

| Query | Fields | Result |
|---|---|---|
| `tangent_chains` | `body`; `faces` (default false); `edge` or `face` (optional) | `body` alone: `kind` `edges`, `chains`: the groups of two or more edges (names) that a fillet or chamfer with a tangent chain rounds together when one of them is selected. With `faces: true`: `kind` `faces`, `chains`: the groups of two or more faces (each by its first name) that a shell, draft, replace face or offset face with a tangent chain takes together. With `edge` (or `face`): `chain`, the chain that holds the edge (face), or the edge (face) alone, and `count`, its length. An edge or face the body lacks is an error; a missing edge's error lists existing edges that share a face with it ([Suggestions for a missing edge](#suggestions-for-a-missing-edge)) |

- Every edge and face is in at most one chain; one in none stands alone.
- An edge chain is the dressups' own (`fillet`, `chamfer`): an edge
  continues into every edge that meets it end to end in the same direction
  (within 0.01 rad) and lies between faces at an angle, and on from those,
  until the chain closes or stops. It stops where the edges turn, as the
  fillet's contour does, and where a concave edge meets a
  convex one. A rounding with a variable radius,
  an asymmetric one or one of curvature continuous (G2) cross-sections
  follows the geometry kernel's own chain instead, which can be shorter
  (it also stops at a vertex where a third sharp edge meets). An edge
  between tangent faces (no dressup rounds it) is in no chain.
- Where a face beside an edge has no normal at a point the rule looks at
  (a surface of revolution on its axis, an earlier rounding that narrows
  to a point at a vertex), the normal's limit along the edge is taken
  there. Each edge at a vertex is weighed on its own: one the rule still
  cannot weigh is left out of the chain at that vertex, while the other
  edges there are weighed as usual, and the query and the dressups'
  selections give no error for it. An edge picked by itself
  is still rounded.
- A face chain is the faces connected through smooth edges (the faces
  meet at less than 0.001 rad along the whole edge), as the face tools grow
  their selections.
- The chains are worked out for the whole body at once, so a client asks
  once per body and looks each hovered item up; the application does so
  per command run (app/COMMANDS.md, `withHoverChain`).

### Features that insert, move or join

The `placement_features` query lists the Timeline features that insert,
move or join what is picked in the 3D view, so that the Timeline can mark
them beside the feature that made a picked body (`BrowserController::showOwners`,
`app/COMMANDS.md` "Timeline marks of the occurrences picked in the view").
Nothing changes.

| Query | Fields | Result |
|---|---|---|
| `placement_features` | `picks`: each `occurrence` (a path from the root; `""` or left out for the root) and optionally `body` | `features`: the uids of the features that insert, move or join one of the picks, each once, in Timeline order (below); `entries`: the occurrences among the picks that have a Timeline entry, in Timeline order |

```json
{"query": "placement_features",
 "picks": [{"occurrence": "O1/O4", "body": "F2.b0"}, {"occurrence": "O2"}]}
→ {"features": ["F5", "F9", "F12"], "entries": ["O2"]}
```

- **`picks`**: each an `occurrence` path from the root (`""` or left out
  for the root) and optionally a `body` seen through it. A body picked in
  a placed component stands for that occurrence too.
- **`features`**: every feature that matches one of the picks, each once,
  in Timeline order (suppressed and rolled-back features too). A feature
  matches a pick when it is:
  - an **insertion** of the picked occurrence: the feature that made its
    component (a new-component operation, Component from Bodies), the base
    feature of a linked component, or the pattern whose copy the
    occurrence is;
  - a **Move/Copy** of the picked body (`move` with the body in `bodies`;
    shared by every occurrence of the body's component), or a Move/Copy
    (`move_occurrence`) or **Capture Position** of the picked occurrence;
  - a **joint** or **as-built joint** with either side on the picked
    occurrence or on an occurrence inside it, a joint with a side on the
    picked body's own geometry (a side without an occurrence), or a
    **rigid group** with the picked occurrence among its members.
- **Paths**: a feature stores its occurrence paths from its own
  component down. Such a path names a pick when the pick's path is an
  occurrence of the feature's component followed by the stored path. So a
  feature of a component placed several times applies to each of its
  occurrences, and a feature of the root names one placement by its full
  path, also through repeated nested subassemblies (`O1/O4` and `O2/O4`
  are told apart).
- **`entries`**: the picked occurrences that a Timeline entry stands for
  ([When components were made and copied](assemblies.md#when-components-were-made-and-copied)):
  made empty, pasted, or inserted as a copy with its history. The last
  occurrence of a pick's path alone: neither a sibling's entry nor that of
  the subassembly it is in. Such a placement has no insertion among the
  `features`; its other features still match.
- An unknown occurrence matches nothing.

Code: `core/model-api/src/placement_features.rs`. Tests:
`core/model-tests/assembly/src/placement_features_3536_tests.rs` (two
occurrences of a component made by a new-component extrude, each with its
own Move/Copy and joint, one on either side; a body Move/Copy in the
component; a component made empty with its entry; a joint on a
body of the root; several picks; Sub placed twice with Pin inside it).

## Long live queries as model jobs

A live `model_query` (docs/mcp.md) reads the window's document on its UI
thread. The analyses that check exact geometry across many bodies or many
positions run on the model's worker as a model job instead, as the
application's own analyses do: `interference`, `assembly_path`,
`contact_check`, `print_overhangs`, `print_thickness`, `print_min_gap`,
`draft_analysis`, `point_cloud_deviation`, `min_radius_analysis`,
`accessibility_analysis`, `thickness_analysis` and `manufacturing_check`
(unless its `check` is `false`)
(`mitcad_mcp::query_jobs::JOB_QUERIES`; the bridge's `mcp_query_job`
names the job of a checked query, empty for one read inline). So does
`sheet_folding` when it looks for a collision (`"collision": true`); a
stage alone is read inline. Their
result is the same as read inline; quick reads stay inline, since a job
stops the background evaluation while it runs.

In a job the query stops on the job's cancel and is rejected as
cancelled:

- `interference`: before each pair and inside each pair's boolean (the
  geometry's `analysis::interferences` takes a progress range whose user
  break is the job's cancel, `geometry::CancelRange` in the bridge); for
  tests the job's delay (`RecomputeMonitor::set_test_delay`) makes the
  check that much longer, ending early on a cancel.
- `assembly_path`: between probes, and inside a probe's overlap
  boolean (`Kernel::interruptible`); for tests the job's delay makes each
  probe that much longer.

Code: `core/mcp/src/query_jobs.rs`, `core/ffi/src/mcp.rs`
(`mcp_query_job`), `core/model-api/src/analysis.rs`
(`interference_json`), `core/model-api/src/assembly_path.rs`,
`geometry/analysis/src/interference.cpp`, `core/cpp/bridge/analysis.cpp`,
`app/MainWindowMcp.cpp` (`mcpQuery`), `app/mcp/LiveServer.cpp`
(`refuseCompeting`). Tests: `core.mcp` (`query_jobs.rs`: which queries
run as jobs, each a query of the API) and the UI test
`tools/ui-mcp-long-query-test.sh`.

## Preview

`preview` takes an `add_feature` or `edit_feature` command and evaluates
it on a copy of the document without committing it. An `add_feature`'s
`component` evaluates it in that component, as
`add_feature` would add it there; the active one when left out. The
result:

```json
{"uid": "F5", "name": "Extrude3", "status": "ok", "error": null, "warnings": [],
 "bodies": [{"uid": "F2.b0", "name": "Body1", "changed": true}], "removed": [], "tool": true}
```

- `bodies`: all bodies at the marker after the command (`changed`: new or
  modified by it; a changed body with faces that keep the look of the body
  they came from also has `face_appearances`, as the `bodies` query's, on
  the previewed shape: [Faces keeping tool
  appearances](solid-features.md#faces-keeping-tool-appearances));
  `removed`: the bodies it removes; `warnings`: what a
  feature that succeeded built with caveats (the `status` stays `ok`).
- A pattern adds `elements`: every element's transform as 3 rows of 4 by
  element number, suppressed ones too, and `element_points`: where each
  element is, by the same numbers ([Where a pattern's elements
  are](solid-features.md#where-a-patterns-elements-are)). A construction feature adds its
  `datum`. A sweep adds `sweep_path`, where its profile lies on its path
  ([sweep](sweeps-surfaces.md#sweep)); a pipe too, with the number of its
  path's sharp corners ([pipe](sweeps-surfaces.md#pipe)).
- A `move`, `move_occurrence` or `move_face` adds `motion`, what its
  motion was worked out from ([What a move's preview
  reports](solid-features.md#what-a-moves-preview-reports)).
- A command that places occurrences elsewhere (a joint, a
  `move_occurrence`) adds `placements`: each occurrence whose
  placement in the design changes, `path` (uids from the root, `O1/O4`;
  an occurrence inside a moved one is listed too) and `transform` (4x4,
  in the design), so a preview can show the bodies where it puts them.
- `instances` (when there are any): the occurrence/body pairs the command
  makes, each `body`, `occurrence` (uids from the root, `O1/O4`; empty in
  the root), `transform` (4x4, in the design) and `visible` (false in a
  hidden occurrence or for a hidden body); a new body has one in each
  occurrence of its component, at that occurrence's placement.
  `removed_instances`: the pairs the command takes away (`body`,
  `occurrence`). Every other body keeps its pairs: a display shows it
  where and when the `instances` query shows it, with
  `preview_body_shape` for a changed one. A body neither shown nor in a
  visible new pair (a hidden body, one in a hidden occurrence, one an
  isolation leaves out) stays hidden, also when the command changes it,
  and no body is drawn without a pair's placement (the app:
  `app/framework/PreviewBodies.hpp`).
- `preview_body_shape(uid)` returns a body as the command leaves it and
  `preview_tool_shape()` the extrusion before its boolean (a split's or
  trim's extended tool: [The extended tool of a split or
  trim](solid-features.md#the-extended-tool-of-a-split-or-trim)).
- `tool_instances` (with `tool`): where that tool is in the design. The
  tool is in its feature's component's coordinates, so there is one entry
  per occurrence of that component (one with an empty `occurrence` in the
  root): `occurrence` (uids from the root), `transform` (4x4, in the
  design) and `visible` (false in a hidden occurrence). A display draws
  the tool, and the app's provisional drag proxy of it, at these
  placements.
- An `edit_feature` preview computes the feature in its own component
  (not the active one) under its own uid, and when the marker is before
  the feature (an editor rolls it back) the feature is computed all the same, the
  later ones staying rolled back. With `through` (the marker
  the editor rolled back from) the features right after it
  that only place occurrences (joints, as-built joints, rigid groups,
  constraint sets, motion links, `move_occurrence` and `capture_position`;
  suppressed ones passed over) are computed too, up to `through`: an
  assembly's later joints and rigid groups hold in the preview as in the
  design, and `placements` lists the occurrences they place. The first
  other feature and those after it stay rolled back, so an edit's preview
  never recomputes later geometry.
- The next command or `clear_preview` drops the preview; committing the
  same command reuses its results.

### Several features in one preview

A `preview` of `add_feature` takes `more` (the
application's Fillet and Chamfer on the edges of several bodies, a
feature for each body): further definitions added after `def` in the same
copy of the document, each as its own `add_feature` would add it (into
`component` when given, the active component otherwise), and computed
together, so that the report's `bodies` mark every body the batch changes
and `preview_body_shape` gives each of them. Nothing is committed; OK adds
them as `add_feature` commands of their own, merged into one undo step
(`merge_undo`).

```json
{"cmd": "add_feature", "def": {"type": "fillet", "body": "F1.b0", "edges": ["E{F1:side1|F1:top}"], "radius": 2},
 "more": [{"type": "fillet", "body": "F2.b0", "edges": ["E{F2:side1|F2:top}"], "radius": 2}]}
```

- The report is `def`'s (`uid`, `name`), with the `warnings`, `infos`
  and `remarks` of every feature of the batch, and its `status` and
  `error` those of the first feature that does not compute. That
  feature's index is `failed_definition`: 0 for `def`, 1 for the first of
  `more`; left out when all of them compute. The application names the
  body of that feature in its message (`Body2: …`).
- `more` with `fit_faces` or `auto_operation` is refused; an empty `more`
  is the plain preview.
- Code: `Document::preview_add_batch` (`core/model/src/document.rs`),
  `PreviewCommand::AddFeature`'s `more` in `core/model-api/src/lib.rs`.
  Tests: `core/model-tests/api/src/batch_preview_3829_tests.rs` (a fillet
  on each of two bodies previewed together; the second failing given as
  1, the first as 0; nothing committed; the refused combinations).

## Scripts

`run_script` (`mitcad-cli run`) takes an array of steps: commands,
queries (`{"query": {…}}`), comments (`{"comment": "…"}`) and expectations
(`{"expect": {…}}`), which check the document after the steps before them. Examples:
`tools/cli/tests/*.json`.

| Expectation | Checks |
|---|---|
| `"bodies": n` | bodies at the marker |
| `"body": "Body1"` (name or uid) | `"volume"`, `"area"` (relative `"tolerance"`, default 1e-6), `"faces"`, `"edges"` (counts), `"has_face"`, `"no_face"`, `"has_edge"`, `"no_edge"` (names), `"min"`, `"max"` (bounding box corners, the same tolerance; a coordinate given as `null` is not checked), `"bbox": {"min", "max"}`, `"center"` (of mass; `"tolerance"` in mm), `"min_face_area"` (every face has at least this area, mm²: no slivers), `"unique_faces": true` (no two of its faces have one name) |
| `"total_volume"` | all bodies |
| `"occurrence"` (a path, or an occurrence placed once) with `"body"` | the body as placed: `volume`, `area`, `center`, `bbox`, `min`, `max`; a name bodies of several components share means the body of the occurrence's component |
| `"instances"`, `"world_volume"` | the visible placed bodies: count, sum of volumes |
| `"feature": "Fillet1"` (name or uid; a name several features share is refused, [Feature names are not unique](#feature-names-are-not-unique)) | `"status"`, `"error_contains"` |
| `"parameter": "d3"` | `"value"` |
| `"sketch": "Sketch1"` (name or uid; of a shared name the only sketch) | `"regions"` (its region keys in any order), `"dof"` |
| `"query": {…}` | `"result"`: the query's answer contains it (objects: the keys given; arrays: element by element; numbers within the relative `"tolerance"`, default 1e-6; an `interference` answer's `pairs` given without `uncomputed` also require that [every pair's overlap was computed](assemblies.md#pairs-without-a-computed-overlap)), e.g. `{"expect": {"query": {"query": "datum", "uid": "F3"}, "result": {"origin": [0, 0, 30]}}}`; `"none"` / `"some"`: no element / at least one element of the answer (an array) contains the value given, e.g. `"none": {"occurrence": "O2"}`; with `"at": "<key path>"` beside them (and no `keep` or `value_kept`), the array at that path of the answer instead, refused when there is none there: no construction plane shown, `{"expect": {"query": {"query": "timeline"}, "at": "features", "none": {"type": "construction_plane", "visible": true}}}` |
| `"body"` with `"keep": "<name>"` / `"volume_kept": "<name>"` | `keep` keeps the body's volume under the name for the later steps of the same script (`run_script` and `mitcad-cli run` alike); `volume_kept` expects the volume kept under it (relative `"tolerance"`), and refuses a name no earlier step kept. A rigid move on an opened design keeps the design's own volume, whatever it is: `[{"expect": {"body": "Body1", "keep": "plain"}}, …, {"expect": {"body": "Body1", "volume_kept": "plain", "tolerance": 1e-5}}]`. `keep` keeps the body's bounding box too; `"scaled": [x, y, z]` beside `volume_kept` expects the kept body scaled about the origin by those factors: the kept volume times their product and the kept box's corners times them, within the relative `"tolerance"` (a Scale on a reported design, whatever its size) |
| `"query": {…}` with `"at": "<key path>"` and `"keep": "<name>"` / `"value_kept": "<name>"`, `"added"` | the number at the key path of the query's answer (object keys and array indices joined by dots: `"area"`, `"bounds.min.0"`); `keep` keeps it under the name for the later steps of the same script, `value_kept` expects the number kept under it plus `"added"` (default 0; relative `"tolerance"`) and refuses a name no earlier step kept, a path without a number, or `at` without either. `"added"` beside a body's `volume_kept` expects the kept volume (times `scaled`) plus it. Two rounds added to a reported sheet, whatever its size: `[{"expect": {"query": {"query": "flat_pattern", "body": "F3.b0"}, "at": "area", "keep": "plain"}}, …, {"expect": {"query": {"query": "flat_pattern", "body": "F3.b0"}, "at": "area", "value_kept": "plain", "added": 3.8628}}]` |
| `"explain": [{query}, …]` beside any expectation | nothing while the expectation holds; when it fails, the queries are asked of the document as it is and their answers (each cut after 8000 characters; a refused query's error) are added to the failure's message, so that a failing run shows why: `{"expect": {"query": {"query": "sheet_state", "body": "F5.b0"}, "result": {"status": "valid"}, "explain": [{"query": "sheet_state", "body": "F5.b0"}, {"query": "faces", "body": "F5.b0", "geometry": true}]}}` |

A spline in a query's answer (`degree`, `control`, `weights`, `knots`, as
the `sketch` and `plane_geometry` queries give a curve) is compared by
where it runs with `"runs"` in its expected geometry:
`{"geometry": {"runs": {"ends": [[52, 6], [68, 6]], "through": [[60, 10]],
"length": 18.5459}}}`: its two ends in either order, points it passes
through (the nearest point of the curve) and its length, each within the
`"runs"` object's own `"tolerance"` in millimetres (default 1e-6), not the
expectation's relative one. A spline the kernel approximates (where two
surfaces cross) has other control points, knots and parameters on another
platform along the same path, so an expectation names where it runs
instead of pinning those (`cli.plane_geometry_bodies`). Lines, circles,
arcs and vertices are compared by their values.

The first failing step stops the script: `steps[4]: expected Body1 to have
volume 48000, got 47961.37`.

A step `{"preview": {"cmd": "add_feature", "def": {…}}}` (or an
`edit_feature` command; a step with no `cmd` whose `preview`
is an object, so a command's own `"preview": true`, as `sketch3d.drag`
takes it, stays the command's) evaluates the command as a command
panel's [preview](#preview) does, committing nothing; the same command
sent next commits what the preview computed. A preview whose `status` is
not `ok` fails the script, unless the step has `"error_contains"` beside
`preview`: then the preview must fail, its `status`
`error` and its `error` containing that text (a panel that refuses
what it is given, before its OK).
With `"result"` beside `preview` its report must contain that value, as a
`"query"` expectation's answer does (`cli.cut_preview_removed`).
With `mitcad-cli run --timings` its line is
`Timing steps[5] preview sheet_flange: 12.40 ms`, so a script times a
panel's previews and its OK apart.

A step `{"query": {"query": "report"}}` (any query; a step with no `cmd`)
asks the query of the document after the steps before it. Its answer is the
step's: one of `run_script`'s `results`, and in `mitcad-cli run --answers`'s
file. A refused query fails the script. So one opening of a design answers
for several changes in turn:

```json
[{"cmd": "set_parameter", "name": "width", "value": "24 mm"}, {"query": {"query": "report"}}, {"cmd": "undo"},
 {"cmd": "set_parameter", "name": "height", "value": "6 mm"}, {"query": {"query": "report"}}, {"cmd": "undo"}]
```

Tests: `core/model-tests/api/src/script_query_6052_tests.rs`.

### Scripts from the timeline

| Command | Fields | Result |
|---|---|---|
| `export_script` | `path` (optional: the file the script is written to), `upto` (optional: `"marker"`, the features before the timeline marker; or a feature's uid or name, the features up to it and with it; every feature when left out) | `steps`, `features` (how many it adds), `omitted` (lines in words); `path` with a path, else `script` (the steps) |
| `run_script` | `steps` (as a script file holds them: commands, queries, comments, expectations), `label` (optional: the undo step's name, default `Run Script`) | `steps` (how many), `results` (the commands' and queries' results) |

`export_script` writes the steps that rebuild the design on an empty one
(`mitcad-cli run`, Run Script in the application) as a script of this
section's form, one step a line:

- a comment naming the script, and one listing what it does not make again
  (the `omitted` lines) when there is anything;
- `set_units` when the document's length unit is not millimetres, and
  `rename_component` of `C0` when the root has another name;
- each parameter no feature owns, by `add_parameter` with its expression,
  unit, comment, group and limits, as soon as the parameters it uses are
  there (before the first feature, or after the feature whose parameter it
  uses);
- each feature in timeline order: a comment with its name (`(suppressed)`
  after it), `add_feature` with its definition, `name`, `uid` and
  `component` (always, the root's `C0` too: the script activates
  components to make others in them) and, for a feature that split bodies
  into pieces, `pieces`, then `suppress_feature` when
  suppressed. The
  definition is the `feature` query's: references are topological names,
  and a slot whose parameter the feature owns names it as it sets it
  (`"distance": "d3 = 20 mm"`, a bare number with the parameter's unit,
  [Values](#values)), a slot using another parameter names it (`"height"`).
  A sketch's driven dimension's reference parameter comes first by
  `add_parameter` with its value, which the sketch takes as its own;
  another feature's measured parameter (a flex item's
  length) is named with its last value (`"length": "d6 = 120 mm"`), which
  makes it the feature's own. The
  feature's own parameters' stars and limits follow by `set_parameter`;
  the components it makes are named and placed (`rename_component`,
  `set_occurrence_transform`), and its bodies named (`rename_body`; a
  feature with more than one body renames each first to a name no body
  has, `Body2 (F3.b0)`, then to its own, as the replay may name its new
  bodies in another order than the design did);
- components not made by a feature by `create_component`, and further
  occurrences of a component by `copy_occurrence` of its first one with
  their transforms, each one before the first feature that lives in it or
  makes a later component. Both place into the active component, so the
  script activates the occurrence's parent first (`activate_component`,
  `"activate": false`). An occurrence whose parent is made later (one moved
  there by `reparent_occurrence`) goes into the root, and once its parent
  is there `reparent_occurrence` moves it in and `set_occurrence_transform`
  gives it its placement;
- `group_features` for each timeline group, `set_feature_visible`,
  `set_datum_display_size` and `set_datum_display_offset` for the light
  bulbs, drawn sizes and moved drawings set,
  `set_occurrence_visible` and `ground_occurrence`, `set_policy` for each
  design policy that is not the general defaults (last, as the defaults
  allow everything the script does before), `activate_component`
  of the active component, `set_marker` when the marker is before the last
  feature the script adds;
- expectations: the number of bodies at the marker and each body's volume
  and face count, by its uid, so that a replay checks itself; with `upto` a
  feature before the marker, those of the design with its marker there.

Each feature keeps its uid, so that later features' references, body uids
(`F4.b0`) and topological names hold in the replay, also where the
design's uids have gaps (deleted features) or its timeline is not in the
order the features were made in. Components and occurrences are made in
the order of their uids, so that they get theirs.

A feature that split a body into pieces (a cut, Split Body, a pattern's
copies) keeps their ids too: a split's first
evaluation numbers the pieces in geometric order (Split Body's along a
planar tool's normal), and later evaluations keep each piece's id by
what the feature remembers of them, so a design edited after the split
(a fold's angle, a cut's depth) can hold its pieces in another order
than a first evaluation of the edited state would number them. The
script's `add_feature` therefore carries that memory as `pieces` (the
design file's `split_pieces` of the feature: each piece's body, volume
and centre); the replay's first evaluation matches its pieces with it,
as a design file opened does. `pieces` goes only with `uid`, as it names
the feature's bodies (`F17.b0`) by its uid; a piece that is neither the
body split nor one of the feature's bodies is refused, and the add's
undo takes the memory away again.

Left out and listed in `omitted`: base features (imported bodies, whose
source is only in the design file) and import placeholders, with the
features that use them or live in a component one makes, and a parameter
that uses a parameter of such a feature (or of a feature after `upto`);
the script then has no expectations, as its bodies differ from the
design's. The simulation studies come last before the expectations, each as the
`add_simulation_study` that makes it again with all of its settings,
without its results. One the script cannot make as it is goes
into `omitted` with its name and the reason: a feature is not in the script,
it uses a material of the design's own or a study that is not made before it,
or it compares results or parameters. Also listed, one line per kind with the
count, what the design keeps beside the timeline that the script does not make again:
appearances, bodies' visibility, materials and appearances, materials,
components' materials and appearances, image references, named views,
analyses, annotations, drawings, comments, selection sets, flat patterns,
print profiles, plates, filament changes and purge volumes, motion studies
and contact sets, acknowledged warnings, import notes, the configuration
table, tables, suppression and visibility that follow expressions,
properties, CAM setups, render settings, gravity, the annotations' text
height, the import's tolerance for joins,
occurrence folders, see-through and flexible occurrences, and a timeline
group whose features are not all in the script.

Refused, in words (`cannot export the timeline as a script: …`): a design
with sketch blocks, with library parts BUILD placed, with parameters that
look values up in its tables, with a component linked from another design
file, from a component library or made by BUILD, placed nowhere or placed
by a Pattern at Points, and one whose components
and occurrences the replay could not give their uids (some were deleted,
or made in another order than the timeline keeps).

`run_script` runs a script's steps (a recorded macro, an exported
timeline) into the open design as one undo step named `label`. The first
step that fails stops it, and the document, its undo and redo steps are as
they were; the error is the step's number from 1 and its message (`Step 2: expected 7 bodies, got 1: Body1`).
A cancel stops it the same way, and nothing of the script stays (`Step 2: the computation was canceled`).
A step that undoes a change made before the script fails the same way,
and so does a script while a command checkpoint is open
([`begin_command`](documents.md#undo-revisions-and-the-saved-state)).

Classes ([Classes of commands and queries](#classes-of-commands-and-queries)):
`export_script` reads or writes the design's files (file IO) and
`run_script` is the application's own workflow (internal): external
clients such as MCP send the commands themselves and read the design with
the queries.

`mitcad-cli export-script <design> [out.json] [--upto …] [--check]` writes
or prints the script; `--check` replays it on a new document and compares
the two (`script_export::round_trip`: features with their uids, names,
types, suppression and status, the marker, parameters, bodies with their
names, volumes within 1e-6 relative, every body's face names, and the
simulation studies the script makes with their settings), exiting
with 5 when the design cannot be replayed by itself. For `--check` a
script's design is built without the solves of its simulation studies, the
commands that keep and use their results and the expectations
(`script_export::unsolved_script`); a script that makes a feature of a
result is run whole. Code:
`core/model-api/src/script_export.rs`, `core/model/src/document/feature_uids.rs`
(`Document::with_feature_uid`), `core/model-commands/src/document/script_omissions.rs`.
Tests: `core.model.api` (`script_export_tests.rs`: the CLI scripts
that bring each command and feature type, on the mock kernel, exported
and replayed equal), the ctests
`cli.export_script` and `cli.script_round_trip.<script>` (one CLI script
of each feature type with the geometry kernel), and the UI tests of macros
and scripts (`tools/ui-macro-record-test.sh`, `app.ui-windows-macro-record`,
`app.ui-macos-macro-record`; [app/COMMANDS.md](../../../../app/COMMANDS.md)).

### A preview's answer from mitcad-cli run

`mitcad-cli run <script> --preview <command.json> <answer.json>` evaluates
the `add_feature` or `edit_feature` command in `<command.json>` after the
script as a command panel previews it ([preview](#preview)), nothing
committed, and writes the preview's answer to `<answer.json>`: its
`status`, `bodies`, a pattern's `elements` and `element_points` and the
rest. The preview is cleared before `--save` and the report, which stay
as they are. A test reads there what a panel shows from the preview, such
as where a pattern's dots are ([Where a pattern's elements
are](solid-features.md#where-a-patterns-elements-are)), with the real kernel.

Code: `tools/cli/main.cpp` (`info_or_run`).

### A query's answer from mitcad-cli run

`mitcad-cli run <script> --query <query.json> <answer.json>` asks the
query in `<query.json>` (as the model's queries take it, for instance
`{"query": "profiles", "sketch": "F1", "measures": true}`) of the document
after the script, and after `--preview` when both are given (its preview
is cleared by then), and writes the query's answer to `<answer.json>`.
`--save` and the report stay as they are. A script's expectations check
an answer; this gives a test the answer itself where it cannot know it
beforehand, such as the region keys of a text in a real font, which it
then extrudes.

Code: `tools/cli/main.cpp` (`info_or_run`). Test:
`cli.sketch_text_overlap_reported`
(`tools/cli/sketch-text-overlap-reported-test.py`, skipped without the
font file): a reported case of letters whose outlines overlap, rebuilt
with the real fonts. One sketch with "Test" and "Roboto Black" in Roboto
Black (the openly licensed font file in the private test files'
`sketch-text-overlap/` under `MITCAD_MITCAD_REPORTED`, found by its
content id) and "Arial Black" in Arial Black where it is installed
(`MITCAD_ARIAL_BLACK`, else the usual Linux path; its text is left out
without it), 10 mm high. Every letter is one region in the sketch's
outline set (an i two: its dot apart) with its counters as regions
outside it (T, t, s none; e, R, A one; B two), no closed curves cross,
and one Extrude of every letter's regions, 5 mm, builds, also after a
Recompute All. Each letter extruded by itself has its regions' area
times 5 mm within 0.1 %: the `profiles` query measures `area` on the
loops' curves (exact, see
[Exact profile measures](sketch-projections.md#exact-profile-measures)), while a
filled counter or a missing piece changes it by that whole area. The one
Extrude's volume is the letters' sum and an i's two pieces add up to it,
both to a part in a million, and the saved design opened again (its
texts laid out from their stored outlines) has the same volume.

### Several queries in one run

`mitcad-cli run`'s `--query <query.json> <answer.json>` may
be given more than once: the queries are asked in turn of the same
document after the script (and after `--preview`), each answer written to
its own file. A test that needs several answers of a design (its faces,
edges, tangent chains and volume) opens it once instead of once per
query; opening a design recomputes it, which for a reporter's design can
take tens of seconds.

The tests on reporters' designs that run mitcad-cli through
`tools/cli/reported_designs.py` (`run`, `timed_run`) print each run's
time and its features that took a second or more (`time <case>: <s> s`,
from `MITCAD_LOG_TIMING`'s `Timing evaluate` lines), so that a check's log
shows where a slow test's time goes. A test of independent cases that
would take more than five minutes one after another runs each case as a
ctest of its own: `cli.taper_many_edges_reported.<case>` (control, upper, both),
`cli.loft_rails_reported.<part>` (607, 610_as_saved, 610_15mm),
`cli.sheet_rim_dressup_reported.<part>` (chain, chamfer_picks, fillet_picks, too_big)
and `geometry.suite.skin.1` and `.2`.

Code: `tools/cli/main.cpp` (`info_or_run`), `tools/cli/reported_designs.py`.
Test: `cli.sheet_rim_dressup_reported.<part>` asks the rim's four queries
of one run.

## References within a command array

MCP's `model_command` runs an array of commands in order as one undo step
(`docs/mcp.md`, "Command arrays"). A later entry uses what an earlier one
made without predicting its ids:

- An entry names its result with `"as": "<name>"`: a letter or `_`, then
  letters, digits, `_` or `-`, at most 64 characters, each name once in an
  array. The name is no field of the command: it is left out before the
  command runs. A single command may have one too; it changes nothing.
- A later entry takes a value of that result with
  `{"ref": "<name>.<path>"}` wherever it takes a value: an id (a sketch's
  `"sketch"`, a curve, a feature's `uid`), a point input, an item of a
  list. The path is the result's keys and list indexes joined by dots:
  `sk.uid`, `l1.made.0` (the line), `rect.entities.4`, `body.uid`. The
  value takes the reference's place as it is (a text, a number, a list or
  an object).
- **Inside a text.** A `ref` text with `<name.path>` in it gives the text
  with each of them replaced by its value, which has to be a text or a
  number: `{"ref": "<a.part>:mount(end_b)"}` is `F7:mount(end_b)` when entry
  `a` placed the derived part `F7`. Several may stand in one text. Only a
  `ref` is read so: a `<` in any other text of a command is just that.
- **Points at the inputs.** A drawing command's result has `inputs`, the
  point at each point input as written ([Sketch
  commands](sketch-geometry.md#sketch-commands)); a first key the result lacks is looked up
  there, so `l1.end` is `l1.inputs.end`, and `outline.points.0` is a
  spline's first point. They are the ends as the caller wrote them,
  whatever the stored orientation: arcs are stored counter-clockwise, so
  a clockwise arc's definition (`start`, `end`) and the `sketch` query's
  `geometry` run from the `end` written to the `start` written, but
  `a1.start` is still the point at the `start` written and `a1.end` the
  point at the `end` written. A centre-mode arc's `end` is a direction
  (a position only), and its `inputs.end` is the end point the arc made
  on that side, so `a1.end` is the arc's end in every mode and either
  turning direction. An open spline's `start` and `end`
  are the points at the curve's own two ends: `outline.start`
  and `outline.end` join a following curve to them, for a spline through
  fit points and for one by control points with a `degree` alike (its
  first and last control points, where the curve ends; the inner ones
  are not on it). A closed spline has no ends and records neither, so
  `outline.end` is refused as a path the result lacks. An input where
  the command makes no point of its own (an arc's `through`) is `null`.

What is checked:

- **Before any entry runs** (for each name in a reference inside a text
  too): a reference that is not `{"ref":
  "<name>.<path>"}` alone with a path, a malformed name or one given
  twice, a reference to a name no entry has, to its own entry or to a
  later one, and a reference as `cmd`. The array is refused with nothing
  run: `applied` false, `entry` the entry, `undone` 0, the error naming the
  reference (`commands[5]: {"ref": "a1.end"}: “a1” is entry 6, which runs
  after this one: …`). A print import takes no references: it reads its
  sources before the array runs.
- **Right before its entry:** a path the result lacks (the error lists the
  keys it has and its `inputs`), `null`, and a value of the wrong kind:
  not a point (`"p<n>"` or `[x, y]`) in a drawing command's point input,
  not a text in a sketch command's `sketch`. The entry is refused, and as
  for any refused entry the entries before it are undone and nothing of
  the array stays (`applied` false, `entry`, `undone`). The command a
  reference makes is checked again as MCP checks every command, so a
  reference cannot make one that MCP refuses (a file read).
- Elsewhere the command checks the value as it checks any: a curve id
  where a constraint takes a point is refused by the constraint.

**Refused and failed entries.** A refused entry (a reference, a field, a
sketch that would no longer solve) undoes the whole array. An entry
whose added or edited feature fails is applied: the array stops after it
(`stopped_at`), and the entries before it and the failed feature stay in
the timeline (edit it, or undo); `results` has the result of each entry
that ran, `ran` how many. Entries without
`as` and references run as they are, and ids written out (`"F1"`, `"p3"`)
are taken as they are.

**When one array is enough, and when a query is needed.** One array
holds a sketch, its curves joined by references, the constraints and
dimensions on them (by `made`, `entities` and `inputs`) and features whose
references are made in the array or picked by geometry: a profile by a
point inside it (`{"sketch": {"ref": "sk.uid"}, "point": [u, v]}`), a
fillet's edges by a filter. A query is still needed for topology the
array cannot name ahead: the faces and edges of a body built in it
(their names come from the modelling history; query `faces` or `edges`,
or pick them by a filter), a profile no point picks alone, and to check
the result. Region keys and edge names from an earlier run are no plan
for a design made the first time: they hold only where the same steps
made the same geometry.

A plate w × h (60 × 40) with its bottom left corner at the origin, a top
side that sags 10 mm inwards (a clockwise arc of radius 50), fully
constrained, extruded by t, in one array; changing w or h afterwards
moves the corners they drive ([Point coordinates as
expressions](#point-coordinates-as-expressions)):

```json
[{"cmd": "add_parameter", "name": "w", "value": 60},
 {"cmd": "add_parameter", "name": "h", "value": 40},
 {"cmd": "add_parameter", "name": "t", "value": 5},
 {"cmd": "sketch.create", "as": "sk"},
 {"cmd": "sketch.add_line", "sketch": {"ref": "sk.uid"}, "as": "l1",
  "start": ["0", "0"], "end": ["w", 0]},
 {"cmd": "sketch.add_line", "sketch": {"ref": "sk.uid"}, "as": "l2",
  "start": {"ref": "l1.end"}, "end": ["w", "h"]},
 {"cmd": "sketch.arc", "sketch": {"ref": "sk.uid"}, "as": "a1", "mode": "three_point",
  "start": {"ref": "l2.end"}, "through": [30, 30], "end": [0, "h"]},
 {"cmd": "sketch.add_line", "sketch": {"ref": "sk.uid"}, "as": "l3",
  "start": {"ref": "a1.end"}, "end": {"ref": "l1.start"}},
 {"cmd": "sketch.add_constraint", "sketch": {"ref": "sk.uid"},
  "constraint": {"type": "horizontal", "line": {"ref": "l1.made.0"}}},
 {"cmd": "sketch.add_constraint", "sketch": {"ref": "sk.uid"},
  "constraint": {"type": "vertical", "line": {"ref": "l3.made.0"}}},
 {"cmd": "sketch.add_dimension", "sketch": {"ref": "sk.uid"},
  "dimension": {"type": "radius", "curve": {"ref": "a1.made.0"}}},
 {"cmd": "add_feature", "as": "body",
  "def": {"type": "extrude", "profiles": [{"sketch": {"ref": "sk.uid"}, "point": [30, 10]}],
          "extent": {"type": "distance", "distance": "t"}, "operation": "new_body"}}]
```

The arc's `end` is written before `l3` exists, so `l3` starts at
`{"ref": "a1.end"}`, the point at (0, h), although the arc is stored from
there to (w, h); `l3` closes the outline on `{"ref": "l1.start"}`. The
dimension's result has `"status": {"dof": 0, …}`.

Rules: `core/mcp/src/array_refs.rs` (`check_refs`, `resolve_entry`),
used by both servers (`core/ffi/src/mcp.rs` `run_commands`,
`app/MainWindowMcp.cpp`). Tests: `core/mcp/src/array_refs.rs` (the rules),
`core/model-tests/api/src/array_refs_1897_tests.rs` (this array with the
mock kernel, refusals, a failed extrusion),
`tools/cli/mcp-array-refs-test.cmake` (through the headless server).

## Point coordinates as expressions

A coordinate of a new point of a drawing command is a number or a text:
`sketch.add_point`'s `at`, and the point inputs of `sketch.add_line`,
`sketch.rectangle`, `sketch.circle`, `sketch.arc`, `sketch.polygon`,
`sketch.slot`, `sketch.ellipse` and `sketch.spline`.

- **A number** is millimetres in sketch coordinates, a position as
  before: nothing holds the point there.
- **A text** is an expression of the document's parameters (`"w"`,
  `"w/2"`, `"h + 3"`, `"2 * pitch"`, also `"20"` or `"0.5 in"`), read as
  a dimension's value is: bare numbers in the document's length unit
  ([Values](#values)). It is evaluated when the command runs and the point
  is drawn there. Then a driving signed `horizontal_distance` (x) or
  `vertical_distance` (y) from the sketch's origin point to the new point
  holds it there, with the text as its value ([Signed point
  dimensions](sketch-constraints.md#signed-point-dimensions)): a parameter's name makes the
  dimension use that parameter, another expression becomes a parameter of
  the dimension's own (`Sketch1 p5 x`). Changing a parameter it uses moves
  the point at the next recompute, to either side of the origin.
- **Frame:** x and y along the sketch's axes from its origin. The origin
  point, a fixed point at [0, 0], is made in the same edit when the sketch
  has none ([Sketch axes and origin as
  entities](sketch-geometry.md#sketch-axes-and-origin-as-entities)).
- **Mixed and shared points:** `["w", 5]` holds x and leaves y free;
  nothing else is fixed or dimensioned, so the sketch's other degrees of
  freedom are the caller's to constrain. A point given by its id (`"p3"`,
  or a reference) is that existing point, with whatever holds it: only
  new points take expressions. To make an existing point follow a
  parameter, add the signed dimension (`sketch.add_dimension`).
- **Result:** as other edits (the new dimensions in `dimensions`, new
  parameters in `parameters`, the origin point among `entities` when it
  was made), and `coordinates`, each coordinate's dimension and the
  parameter it uses: `[{"point": "p5", "axis": "x", "dimension": "k7",
  "expression": "w", "parameter": "w"}]`.
- **Refused**, with the sketch and the parameters as they were: an
  expression that does not evaluate (`end.x: parameter nope does not
  exist`), one at an input where the command makes no point of its own
  (an arc's `through`, a circumscribed polygon's `vertex`: `through: the
  command makes no point of its own there, …`), a text in a field that is
  only a position or a direction (an arc's centre mode `end`; a move's and
  a scale's fields say so in words, see [3D sketch coordinates as
  expressions](#3d-sketch-coordinates-as-expressions)),
  and coordinates that over-constrain or contradict the
  sketch (on a fixed point: `the coordinates written as expressions would
  over-constrain the sketch: …`). A later constraint that the coordinates'
  dimensions already imply, or that contradicts them, is refused as any
  such constraint is.
- Number coordinates and point ids add no dimension.

```json
{"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": ["w", 5]}
```

in an empty sketch gives `"made": ["c1"]`, `"inputs": {"start": "p2",
"end": "p3"}` and `"coordinates": [{"point": "p3", "axis": "x",
"dimension": "k1", "expression": "w", "parameter": "w"}]` (the origin
point made for the dimension is `p4`); after `set_parameter w` 80 the end
is at (80, 5).

Code: `core/sketch/src/inputs.rs` (`DrawnInputs`), read by the drawing
commands in `core/model-api/src/sketch.rs`. Tests:
`core/model-tests/sketch-points/src/sketch_expression_points_1897_tests.rs`.

## 3D sketch coordinates as expressions

A 3D sketch's drawing commands take coordinates written as expressions:
[Coordinates written as
expressions](sketch-3d.md#coordinates-written-as-expressions). The planar
sketches' are in [Point coordinates as
expressions](#point-coordinates-as-expressions); this section adds the
planar fields that take no expression, and the pattern centre that does.

**Planar position fields.** A field that is only read once cannot follow
parameters, and a text in it is refused in words: `sketch.move`'s `by`
(`"by" of a move is read once, so it cannot follow parameters: give
numbers`), `from`, `to` and `rotate`'s `center` (`… give numbers or an
existing point`), and `sketch.scale`'s `center`. A circular pattern's
`center` (`sketch.circular_pattern`, `sketch.edit_pattern`) is a point of
the sketch: written with an expression, the new centre point is held by
signed `horizontal_distance` and `vertical_distance` dimensions from the
origin in both coordinates (a number coordinate as a length of its own,
`"0 mm"`) instead of being fixed, so that the pattern follows the
parameters:

```json
{"cmd": "sketch.circular_pattern", "sketch": "F1", "entities": ["c1"], "center": ["w/2", 0], "count": 6}
```

Code: the planar fields in `core/model-api/src/sketch.rs`. Tests:
`core/model-tests/sketch-points/src/sketch_expression_points_1912_tests.rs`.

## Errors: message, places and detail

What a person reads never names topological names (`E{…}`, `V{…}`,
`F3:side(…)`, a bare `F1:top`), sketch region keys (`r{…}`), internal ids
(`k5`, `p15`, `c14`, `F57`, a body's `F2.b0`) or coordinates
(`docs/ui-conventions.md` "What a message says"). So a
failure is structured (`notice::FeatureError`): its `message` in plain
words, its `places` (faces, edges and vertices of a body, a sketch's
regions, points in the model's space), and its `detail`, the same with
the names, ids and points, for agents and the log.

Where a result gives text, that text is the agents': a command's `error`,
`failed_features[].error`, the `timeline` and `feature` queries' `error`,
MCP's results. The person's side is beside it: `error_notice` of a
command's result and `message` and `places` of each failed feature, an
error notice in the feature's `notices`, and a preview's error notice.
A refusal of a command (the `Err` of `command`, `query` or `preview`
through the application's bridge) is its message, then a last line
`[placed: {"message": …, "detail": …, "places": […]}]`; the application
shows only the text before that line, and a sketch refusal's
`[conflicts: …]` line stays last. The geometry kernel throws the same
form (`placed_error`, `geometry/include/mitcad/geometry/user_error.hpp`),
which the bridge reads into the feature's error.

An example, a chamfer wider than the face beside its edge:

```json
{"error": "Chamfer4: the chamfer of edge E{F2:end(…)|F2:side(c1[c4,c2])} is wider than face F2:side(c1[c4,c2]), which it would take away, and cannot meet face F2:start(…) beyond it",
 "error_notice": {"level": "error", "target": "F4",
                  "message": "Chamfer4: the chamfer is wider than the face beside its edge and would take that face away, but cannot meet the face beyond it",
                  "places": [{"kind": "edge", "body": "F2.b0", "name": "E{…}"},
                             {"kind": "face", "body": "F2.b0", "name": "F2:side(c1[c4,c2])"},
                             {"kind": "face", "body": "F2.b0", "name": "F2:start(…)"}]}}
```

A point is a place too, `{"kind": "point", "at": [28.28, -28.28, 202]}`,
where an error says where in the model's space; its coordinates are in
the detail, never in the message. So is a straight line between two
points, `{"kind": "segment", "from": [0, 0, 0], "to": [40, 0, 0]}` (a side
of the outline a sketch offset is refused for). So is an occurrence,
`{"kind": "occurrence", "path": "O1/O4"}` (its path of uids from the
root: what holds a joint's side), painted as every body it
places, and a joint or constraint set, `{"kind": "joint", "feature":
"F7"}` (the joints of a loop that cannot all hold), painted
as the pointer over its Browser row draws it.

An older text, or an imported one, that still names them is cleaned on
the way: the names become their kind in words ("an edge", "a face", "a
body") and their places, a coordinate tuple "a point" and a point place,
and the text as it was the detail. Tests:
`core/model-base/src/notice.rs`, `core/model-tests/api/src/user_text_guard_tests.rs`,
`geometry/tests/test_user_text_scan.cpp`.

## Errors

What an agent tells the user of an error in an MCP result, and what it
keeps. An error there has up to three parts, the same as a
feature's failure ([Errors: message, places and
detail](#errors-message-places-and-detail)):

| Field | What it is | Use |
|---|---|---|
| `error` | the short cause in the design's words: the feature's name and what is wrong, without topological names, region keys or coordinates (an MCP text still names an array's entry, `commands[2]`, and a failed feature's uid, `F57`) | summarize this to the user |
| `error_detail` | the same text with the exact names, ids and coordinates the short one leaves out, word for word as the model gave it; only where it differs from `error` | keep it whole for diagnosis and bug reports; do not shorten or paraphrase it |
| `places` | the faces, edges, vertices, sketch regions, points, occurrences and joints the error is about, each with its exact persistent reference (`name`, `body`, `sketch`, `at`, `path`, `feature`) | select or query that geometry with them (`model_query`, `ui_select`); a place is never replaced by a shorter label |

An error with nothing to place has `error` only. A result's keys are in
alphabetical order, so its text shows `error` before `error_detail`.
Where they are:

- **A refused `model_command`** (`isError`, `applied: false`; in an array
  also `entry` and `undone`): nothing of the call stayed. Its `error`,
  `error_detail` and `places` as above.
- **An applied `model_command` whose added or edited feature fails**
  (`isError`, `applied: true`; in an array `stopped_at`): the feature
  stays in the timeline. `error` is `F57 (Chamfer3) was added but failed:
  <the short cause>. It stays in the timeline; …`, `error_detail` the
  same with the exact cause, `places` those of the failed features. Each
  entry of
  `failed_features` keeps the model's form ([Failed features in command
  results](#failed-features-in-command-results)): `error` exact,
  `message` the short cause where it differs, `places`.
- **Other tools' errors** (`model_query`, `model_export`, `model_render`,
  `model_reference`): the same, where the model's text carries places.
- **The `timeline` and `feature` queries:** a failed feature's `error` is
  the exact text; its short cause and its places are its error notice in
  `notices` (`level` `error`, `message`, `places`).

```json
{"applied": false, "entry": 1, "undone": 1,
 "error": "commands[1]: an edge is listed more than once; the 1 step(s) of the entries before it were undone",
 "error_detail": "commands[1]: edge E{F2:end(r{…})|F2:side(r{…})} is listed more than once; the 1 step(s) of the entries before it were undone",
 "places": [{"kind": "edge", "body": "F2.b0", "name": "E{F2:end(r{…})|F2:side(r{…})}"}]}
```

For a bug report keep the whole result as it came: `isError`,
`applied`, `entry` or `stopped_at`, `error`, `error_detail`, `places`,
`failed_features`, warnings and notices. Tell the user the `error`; quote
`error_detail` and `places` only where the exact reference matters.

**The exact text.** A client that reads names from an MCP result's error
reads `error_detail` where there is one, else `error`: that is the model's
exact text word for word (`FeatureError::agent_text`). The model's own
results keep their own form: a command's `error` and `error_notice`,
`failed_features`, and the queries. Tests: `core/mcp/src/tests.rs`
(`a_refusal_with_long_names_leads_with_its_short_cause`).

## Notices

What the model tells the user has a level
(`docs/ui-conventions.md` "Messages and severity"): a notice is
`{"level": "error" | "warning" | "info", "message": …, "target": …,
"places": […]}` (`mitcad_model::notice::Notice`; `target` only when it is
about something: a feature's uid, an annotation's name or id, a sketch
item; `places` only when it has some). *Error*: the result is missing, the
work stopped; *warning*: it ran, but something is wrong in the result or
left out (never how it was built: a fillet built as rings, with the
faces' cut-outs cleared, or with the kernel's own tangent chains warns
only where its result is faulty); *info*: a neutral fact.
Success, hints and progress are the application's own; states
(suppressed, rolled back, inactive, hidden, pending, driven) are no level.

**Places**. A notice's `message` says what is wrong in the
design's terms and names no face, edge or vertex by its topological name
(`E{…}`, `F4:side(…)`, `V{…}`), which the user sees nowhere: "The fillet
hangs 0.06 mm past the edge of the face beside it. Check the result." The
places it is about are its `places`, each one of

- `{"kind": "face" | "edge" | "vertex", "body": "F2.b0", "name": …}`: a
  face, an edge or a vertex of a body by its topological name (`body` left
  out where it is not known);
- `{"kind": "point", "at": [x, y, z]}`: a point (millimetres, in the
  body's component);
- `{"kind": "segment", "from": [x, y, z], "to": [x, y, z]}`: a straight
  line between two points, in the same coordinates;
- `{"kind": "box", "min": […], "max": […]}`: a small box;
- `{"kind": "region", "sketch": "F1", "name": "r{…}"}`: a region of a
  sketch by its key (`sketch` left out where it is not
  known), which the application paints as the profile.

Agents find and select them by those names; the application paints them in
the view while the pointer is over the notice. A message the model builds
with topological names or region keys in it has them taken out into its
`places`, each named in the text by its kind instead ("the fillet of an
edge", "at a vertex", "faces" for a list, "has no profile";
`notice::plain_message`). A reference a sketch change renamed reads "an
edge found again after a change in Sketch1. MitCad used the edge it found
in its place; Auto Fix in the feature's context menu writes that edge into
the feature and clears this warning" ("a region found as 2 regions …" for
a split region; the second sentence says what MitCad did and how the
warning goes), its old and new names its places; a
feature's references of one kind a change in one sketch renamed are one
notice, "2 edges found again after a change in Sketch1. …"
(`notice::merge_found_again`). A face whose pieces are one face again and an
edge on a renumbered piece give that reason in place of the sketch
([Names after a sketch
change](#names-after-a-sketch-change);
`notice::found_after`). Such a notice also names the references
as the feature stores them, one place each, in its `picks`
(`{"kind": "region", "sketch": "F1", "name": "r{…}"}` for a profile; left
out for every other notice): a command panel marks those picks of its
inputs with the notice's level. The places the
geometry gives with its warnings (`Kernel::note_places`) come after them,
and names without a body are of the body those give or the feature sets.
The `error` of a feature and the `warnings` and `infos` arrays keep the
model's own text; the logs too.

- **Features.** The `timeline` and `feature` queries, and the `joints`
  query's joints, links, constraint sets and rigid groups, give a
  feature's `level` (null when it has nothing to say) and its `notices`
  (when any), from one function (`feature_level`, `feature_notices`):
  failed an error (its error), built with warnings a warning (one notice
  per warning; one for the references of a kind a change in one sketch
  renamed), built with infos information (one notice per info), an
  import note information, then its remarks information
  (listed in its `remarks` too, and not counted in its
  `level`, so a feature with remarks alone has a null level). An import
  note or infos alone do not make the status `warning`: the feature is
  `ok` with the `info` level. `error` carries only a failure, never the
  warnings or the import note.

  ```json
  {"uid": "F4", "name": "Rim", "status": "warning", "error": null,
   "level": "warning",
   "notices": [{"level": "warning",
                "message": "The fillet runs onto a face beside it and leaves an edge there, 53 degrees between the faces. Check the result.",
                "target": "F4",
                "places": [{"kind": "face", "body": "F1.b0", "name": "F4:fillet(E{F1:top|F3:side0})"},
                           {"kind": "face", "body": "F1.b0", "name": "F2:fillet(E{F1:side0|F1:top})"},
                           {"kind": "edge", "body": "F1.b0", "name": "E{F2:fillet(E{F1:side0|F1:top})|F4:fillet(E{F1:top|F3:side0})}"},
                           {"kind": "point", "at": [30.0, 0.55, 19.7]}]}]}
  ```

  A preview's result (`preview`) gives its warnings as such notices too,
  without `target`, and a failed preview's error first; its information
  after them, as `info` notices (its `infos` keep the model's own text; the
  line about an own parameter OK will keep as a user parameter is the same
  in both, as it quotes the user's names); then its remarks, as `info`
  notices with their places, their messages in its `remarks`.

- **Command and query results.** A result with `warnings` lists them in
  `notices` as warnings too (`notice::add_notices`, in the command and
  query dispatch and for the bridge's imports); notices a result gives
  itself come first. The `warnings` key stays beside them for readers of
  that key; new readers read `notices`.
- **Imports.** The `import_f3d`, `import_fcstd`, `import_ifc` and
  `import_solidcraft` results have `notices` from their items' outcomes
  (one per outcome that is a warning or an error, with a count, the worst
  first; `notice::outcome_notices`), then the report's warnings:

  | Import | Information | Warning | Error |
  |---|---|---|---|
  | `.f3d` (replay) | parametric | partial, fallback, skipped | |
  | FreeCAD | body, component, occurrence, included, parametric | partial, fallback, skipped | |
  | IFC | parametric, stored, mesh, mixed, occurrence, component, axes, cut | partial, not imported | failed |
  | SolidCraft | parametric, skipped (nothing to bring in) | partial, unmapped | failed |

  Each outcome keeps its own word in the report's rows (`Outcome::level`
  gives its level). The other imports' `warnings` are warnings.

  The `import_ipt`, `import_iam`, `import_rvt` and `import_dwg` results
  (and their reports) have `notices` the same way, then the
  report's warnings:

  | Import | Information | Warning | Error |
  |---|---|---|---|
  | `.ipt` bodies (`BodyOutcome`) | imported | a solid that is not valid | not built |
  | `.iam` files (`FileOutcome`) | part replayed, part as its stored bodies (asked, or no history), sub-assembly placed | a part's replay that fell back to its stored bodies, a file not found (its component empty), a sub-assembly that contains itself | a part not imported |
  | `.rvt` elements (`mitcad_import_rvt::Outcome`) | features, parts, mesh, reference body | box | not built |
  | `.dwg` entities (`EntityOutcome`) | taken, 2D entities left out by design | a 3D entity left out, a body that is not valid | a body not built |

  An `.ipt` part replayed with its history has the replay's notices (as
  `.f3d`) with its bodies'; the watchdog's notes are warnings. An `.iam`
  import's placements that do not agree with the displayed ones
  and parts' bodies outside their stored range boxes are warnings with
  their counts; an `.rvt` import's elements of the kinds built as features
  that came in otherwise, its walls' missing openings and its links whose
  models were not found are warnings too. The enums are in
  `mitcad_import_base::outcomes` (`.ipt`, `.iam`, `.dwg`, built in
  `mitcad-ffi`) and `core/import-rvt/src/outcome.rs`.
- **Annotations.** A broken annotation is a warning: its entry in the
  `annotations` and `drawing` queries has `level` `warning` and a
  `notices` entry about it, its `error` the reason; one laid out
  with a caveat (`warning`) likewise.
- **Sheet metal.** The `sheet_state` query's `notices`: what invalidated
  the sheet an error, what blocks it a warning, each about its feature.
- **Sketches.** The `sketch` query's `notices`: a solve that did not
  converge or conflicting constraints (its `error`) an error, redundant
  constraints a warning per offset, pattern and the sketch's own
  (`An offset: 2 dimensions follow from the others`,
  `Redundant: 1 constraint follows from the others`; also in its
  `warnings`, with their entities in `warning_entities`, and the ids in
  `redundant`), a redundant constraint that still takes freedom away
  information about it (its `target` the constraint: `the
  Symmetry partly repeats the others; it still removes one degree of
  freedom`), unmet inactive constraints
  information (`Inactive constraints the geometry does not meet: k5`); the
  sketch's warnings as warnings.

Tests: `core/model-base/src/notice.rs` (the type, the warnings read,
`add_notices`, `outcome_notices`), `a_feature_s_level_is_its_worst_notice`
(`core/model/src/document/import_notes.rs`), the `.rvt` import's
`the_house_wall_attached_to_its_roof_names_it` (the house project's box and
missing openings), `a_solve_s_states_have_their_levels`
(`core/model-api/src/sketch.rs`), `import_notes_survive_save_and_reopen`
(`core/model-tests/files/src/import_notes_tests.rs`), the broken
annotations of `core/model-tests/analysis/src/annotation_tests.rs` and
`core/model-tests/drawing-views/src/drawing_annotation_tests.rs`.

## Modeling hints in MCP command results

The MCP `model_command` tool returns `hints` by default: up to three short
findings about features the call added or edited. Each has `rule`, `target`
(the feature uid), `message` (the finding and advice), and `guide` (`topic`
and `anchor`, read with `model_reference {"guide": "<topic>"}`).

The rules are `sketch-underconstrained`, `fixed-placement`, and
`volatile-parent`, shared with the `design_review` query. Untouched features,
merely recomputed dependants and old failures are not included. An empty
`hints` array means no finding for the edited features. A stopped command
array reviews only the entries that actually ran; a refused and rolled-back
array returns its refusal without hints. Undo and redo produce no hints.

Set `"hints": false` beside `command` to omit feedback and avoid the review
query. It is a boolean. This works with `timeline: "changed"`, `"full"`, or
`"none"` in both headless and live MCP; it is not a field of an individual
model command. These are modeling suggestions, not errors or extra edits.

## Design policy

Every owner, the root and each component, has a policy of ten settings
of its own (`core/model/src/policy.rs`,
`core/model/src/document/policy.rs`); nothing is inherited through the
hierarchy. A policy governs new actions only: changing it never deletes,
moves, detaches or recomputes anything, and what breaks it is reported as
a violation.

The general defaults allow everything: every setting is
true and `movement` is `free`, so a design is a hybrid of parts and
assemblies, and the `part` and `assembly` presets are the stricter
choices.

| Setting | Allows | General default |
|---|---|---|
| `sketches` | creating or moving sketches directly into the owner | true |
| `features` | creating or moving modelling features directly into it | true |
| `components` | creating, inserting, pasting or moving components directly under it | true |
| `attach_to_others` | its sketches on another owner's face or plane | true |
| `attachments_from_others` | other owners' sketches on its faces and planes | true |
| `first_sketch_attaches` | its first sketch on another owner's face or plane, also when `attach_to_others` is false | true |
| `first_sketch_attachments_from_others` | other owners' first sketches on its faces and planes, also when `attachments_from_others` is false | true |
| `reference_others` | its sketches and features referencing other owners' geometry | true |
| `references_from_others` | other owners referencing its geometry | true |
| `movement` | kept moves of its components: `free` every move, `joints` only along joints, assembly constraints and rigid groups, `play` none; the built-in presets leave it as it is ([Movement levels of components](assemblies.md#movement-levels-of-components)) | `free` |

- **Containment.** A sketch counts under `sketches` only; a child
  occurrence (also one a feature makes: Component from Bodies, a new
  component operation, a pattern of occurrences) under `components`.
  Assembly features that arrange occurrences (joints, as-built joints,
  joint origins, rigid groups, assembly constraints, occurrence moves,
  captured positions, patterns at points) are not modelling features.
  Nor are Rectangular, Circular and Path Pattern and Mirror of components
  and construction planes, axes and points: an owner with
  the `assembly` preset holds its own datums and lays out its components
  with patterns ([An assembly's datums and patterns of components](assemblies.md#assembly-datums-and-patterns)).
  The base feature that holds a linked design's bodies (a linked
  component's, and each component's of a design linked with its
  components) belongs to the link, not to the owner: a linked design whose
  root or sub-assembly has the `assembly` preset keeps it here, and a
  holder with it links designs. So does everything else a link brings (the
  features of a linked component, which is read only, and the components
  its design places): it breaks no containment setting here, so a design
  that breaks its own policy is still inserted and updated.
- **Sketch attachment** is a sketch's `plane_link` to another owner: both
  the sketch's owner's `attach_to_others` and the other owner's
  `attachments_from_others` must allow it. It is not also checked by the
  reference settings. An owner's **first sketch** (a sketch of the owner
  that no other sketch or modelling feature of the same owner precedes in
  the timeline) may also attach when the sketch's owner has
  `first_sketch_attaches` and the other owner
  `first_sketch_attachments_from_others`: on each side either
  of its two settings allows it. So under the `part` preset a new
  component can start with a sketch on another component's face. Later
  sketches follow the first pair only. When both settings of a side are
  off for a first sketch, the violation and the refusal name the first-sketch setting
  (`… does not allow its first sketch to attach to other components`,
  `… does not allow first sketches of other components to attach to it`).
  Reordering or deleting follows the usual rules: a sketch that stops
  being the first, and so breaks the policy, is a violation (refused by a
  command, listed and counted, never detached).
- **References** are every other link to another owner's geometry: linked
  projections, an extrusion's or revolution's `object_links`, a combine's tools in
  occurrences, a combine's or split's `tool_links`, a sweep's `body_links`
  and a construction plane's, axis's or point's `links` and `datum_links`.
  The consumer's `reference_others` and the source's
  `references_from_others` must allow them. An unlinked projection
  (`"linked": false`) keeps no link and is never refused. Joints and
  assembly constraints are not governed by the reference settings.
- Same-owner attachments and references are never governed.

**Presets.** `hybrid` (Hybrid in the application): the general defaults,
everything allowed; `defaults` (an older name) is accepted as an alias. `part`: sketches and features, no components; `assembly`: no
sketches or features, components allowed. `part` and `assembly` refuse
sketch attachment in both directions, except first sketches (`part`: both first-sketch settings on;
`assembly`: `first_sketch_attaches` off, as it has no sketches, and
`first_sketch_attachments_from_others` on), and allow references in both
directions. A preset is only a set of values; a policy without sketches is
recognised as `assembly` whatever its `first_sketch_attaches`.

**New designs** (`Document::new_design`, the bridge's
`new_design_document`, File > New, MCP's `document_create` and the live
`document_new`, a project's `new_design`) start with the root and an empty component `Component1`,
active, both with the general defaults: the first sketch or
feature goes into Component1, Component1 takes components, and a
component's sketches may lie on Component1's faces. Component1 is named
as any new component is (`Component1`, `Component2`, …); a design file
keeps the name it stores (`Part1` in older designs). Neither policy is stored, as they are the defaults. They are in
millimetres unless made in another unit (`Document::new_design_in`,
[New designs in other units](#new-designs-in-other-units)). That is the
Hybrid preset's start; the Assembly and Component presets start
otherwise ([Presets of new and closed designs](#presets-of-new-and-closed-designs)). `Document::new`
(and so the importers and `mitcad-cli`) has the
general defaults everywhere. Components get the general defaults when
made (`create_component` takes `policy`, a preset name or settings; the
application's New Component, the command and the browser's, gives none);
copies (Paste New, Make Unique, an unlinked insert) keep their source's
policy and an inserted design brings its root's; a new component that Move Features
into a Component makes keeps the link settings of the owner the features
came from, with containment allowed.

**Linked designs.** A linked component follows its design's policy, with
every setting: the policy of the design's root, or of its one component
when the link stands for that ([A one-component design
inserted](assemblies.md#a-one-component-design-inserted)), whatever the link
is (plain, with its components, with options, chosen parts, an envelope,
sketches and construction geometry only, a library part). It takes it when
it is inserted and whenever its changed file is read: Update Link, Update
All Links, opening the holding design, Edit in Place taken back, Choose
Linked Parts, Show as Envelope; a library part when it is taken to another
version. A change of the policy alone in the design is a change of its
file: Update Link takes it as one undo step. A policy set on the linked
component here (`set_policy`) stays until then, when the design's takes
its place. A linked component of the design itself brings the policy it has
there: when A links B and B links C, C's changed policy reaches A once B
is updated and saved. A link saved before it followed the policy (no
`policy` in its `link` in the design file) takes its unchanged design's
once, at the next opening or Update Link, with the line `<component> takes
the design policy of <file>`. A linked circuit board's file has no policy:
its component keeps its own. Code:
`core/model/src/document/linked_policy.rs`; tests:
`core/model-tests/links/src/linked_policy_6600_tests.rs`.

**Designs opened.** A stored policy (`root_policy`, a component's
`policy`: written whenever it differs from the general defaults, so every
`part` and `assembly` and every changed setting) keeps its values. An
owner without a stored policy reads the general defaults, everything
allowed, also in a design file written when other defaults held: such a
design's root and first component keep the presets stored with them, and
an attachment that broke those defaults (`attach_to_others` and
`attachments_from_others` false) is no violation. Nothing is recomputed,
moved or detached when a design is opened; the policy governs new
actions only.

**Enforcement.** Every JSON command and preview (`Document::command`,
`run_script`, `preview`, the bridge's `add_base_feature`) is checked:
the change is computed on a copy of the definition and refused, with the
reason, when it adds a violation, before anything is evaluated or
committed. Violations are counted per owner, setting, object and owner on
the other side, so editing an existing sketch or feature that breaks a
setting is allowed, a new link of it that breaks one is not, and removing
violations always is. Moves (`move_to_component`, also into an existing
component), pastes, inserts and new components are covered by the same
check: a move that would put a sketch where sketches are refused, or
change which owner an existing link reaches into one that refuses it, is
refused atomically. Importers that call the model directly replay a file
as it is and are not checked (`Document::without_policy_checks` around
commands they run). Activating an owner is always allowed; nothing is
redirected into another component, except a new component (below).

**A new component beside a part**. A new component that would
go under an owner whose policy has `components` false, from
`create_component` (New Component, also the browser's on a part) or from a
feature's new-component operation (`add_feature`, and `edit_feature` when
the edit makes the component), is placed instead in the nearest owner
above it that takes components: along the owner's first occurrence path
from the root, its parent, then that one's parent, up to the root. The
new occurrence's transform composes the owner's placement in that owner
(at the marker) with the one asked for, so nothing moves; a feature
itself stays in its own component, with the same geometry, and only its
component's parent changes. The reply names where it went: `placed_in`
(that owner), `instead_of` (the refusing owner) and `placement_warning`,
the text the application shows as a hint (`Bracket does not take
components (its policy): New Component made in Assembly instead`, or
`…: Extrude3's new component made in …`). It is one undo step, and the
active component follows the usual rule (the new component when
`create_component` activates it). When no owner above takes components,
the command is refused, with that reason. Commands run without
policy checks (importers) place it where asked. Under the general
defaults every owner takes components, so this happens only below an
owner set to `part` or with `components` turned off.

| Command | Fields | Result |
|---|---|---|
| `set_policy` | `component` (uid or name; the active one when left out), `preset` (optional, applied first), `policy` (optional: settings to change, the others stay) | `component`, `policy` |

`set_policy` is one undo step named `Policy of <name>` that recomputes
nothing.

| Query | Fields | Result |
|---|---|---|
| `policy` | `component` (default: the active one), `preset` and `policy` (optional: report as if set) | `component`, `name`, `active`, `policy` (the nine settings and `preset`: `hybrid`, `part`, `assembly` or null), `settings`: per setting in the order above `setting`, `allowed`, `count`, `items` (each `type`: `sketch`, `feature` or `occurrence`, `uid`, `name`, `component`, `component_name`, `others`: `uid`, `name` of the owners on the other side); `refusals`: for each blocked containment setting the reason a new object is refused; `presets`: `hybrid`, `part`, `assembly`, each `preset` and `conflicts`, the blocked settings of that preset the owner's present objects would break, each `setting` and `count` (empty: the preset fits the owner as it is) |
| `policies` | | every owner: `component`, `name`, `policy`, `violations` (count) |
| `sketch_supports` | `component` (default: the active one) | `component`; `denied`: owners whose faces and planes its next sketch (made at the marker; while the component has no sketch or modelling feature before the marker, its first, and the first-sketch settings apply) cannot be attached to, `component`, `name`, `reason`; `denied_paths`: the occurrence paths (`O1/O4`, `""` for the root) that show them, with the reason; `sketches`: the reason the component refuses sketches, or null |

Violations list each object once per setting: for containment the
objects directly in the owner (not the whole subtree), for attachments and
references the consumer sketch or feature (not each projected edge), with
the owners on the other side. The `components` query includes each
component's `policy`, and the design file stores `root_policy` and a
component's `policy` when they are not the general defaults (missing
settings are their general default, true; a stored policy has every
setting, except in an older file the two first-sketch settings, which
then read as on). The application leaves denied geometry
out of sketch-plane picking and its hover highlight
([app/COMMANDS.md](../../../../app/COMMANDS.md), "Design policy").
`set_policy` is an MCP model command and the three queries are MCP
read-only queries. Tests: `core/model-tests/assembly/src/policy_tests.rs`.

### Presets of new and closed designs

A new design's preset (`DesignPreset`, `core/model/src/policy.rs`; the
ids `hybrid`, `assembly`, `part` and `drawing`, the last one
[Drawing Only](#drawing-only-designs)) sets its first layout and policies
(`DocState::new_design_with_preset`, `core/model/src/document/policy.rs`;
the same for `Document::new_design_from_preset`, the bridge's
`new_design_document_from_preset` and a project's `new_design` with
`preset`):

- **Hybrid** (also every new design made without a preset): the root and
  an empty, active `Component1`, both with the general defaults.
- **Assembly**: the root alone, active, with the Assembly policy.
- **Component**: the root alone, active, with the
  Component policy (`Policy::PART`), no component definition and no
  occurrence. The first sketches, features and bodies are the root's own,
  and the root takes no components: `create_component` and other new
  components there are refused with the policy's reason. Its file stores
  the root's policy only (`root_policy`). Like any new design it is
  empty for an import (`has_content` false: a STEP file comes in
  unwrapped). A design of the other Component layout of older designs (a
  Hybrid root and `Component1` with the Component policy, active) opens
  as saved: its active owner, contents and policies do not change.

**The preset a design is** (`DesignPreset::of_layout`, `of_design`;
`Document::design_preset`), read from the root's policy and the structure,
or none for a custom layout: the root an Assembly is Assembly; the root a
Component with no occurrence placed in it is Component; the root Hybrid
with one component definition, a Component placed once directly in the
root, and no feature of the root's own is Component (the other Component layout);
any other Hybrid root is Hybrid. The `components` query gives it as
`design_preset` (null for a custom layout), the Browser Root's icon.

**Closed designs** (`file::design_preset_of_text`, `design_preset_of_file`;
the bridge's `design_preset_of_file(path)`: the id, empty for a custom
layout, an error for a file that cannot be read or is no design file) are
read from the file's saved `root_policy`, `components` (their `policy`),
`occurrences` (`component`, `parent`) and the features' `component`, with
nothing else of the file checked, nothing loaded and nothing computed, so
that the design lists can show it for every design on a reading thread. A
file of version 1, or one without components, is the root alone with the
general defaults: Hybrid.

**Changing a preset where it fits.** The `policy` query's `presets` give,
for each preset, the blocked settings the owner's present objects would
break under it (`conflicts`, each `setting` and `count`). An empty list
means the preset fits as it is: a Hybrid root with geometry of its own and
no occurrence placed in it can take Component, one undo step with
`set_policy` that changes no content, undone in one step. A root with
components placed in it lists `components` for Component; one with
sketches or features of its own lists them for Assembly. The application
offers only the presets that fit from the Browser Root's icon and says
why the others do not ([app/COMMANDS.md](../../../../app/COMMANDS.md),
"Design presets' question and icons"); the policy commands themselves keep
their rules (a policy governs new work only).

Code: `core/model/src/policy.rs`, `core/model/src/document/policy.rs`,
`core/model/src/file/mod.rs`, `core/model-api/src/policy.rs`,
`core/model-api/src/components.rs`, `core/ffi/src/lib.rs`. Tests:
`core/model-tests/assembly/src/design_preset_3547_tests.rs` (a new
Component design in inches: the root active with the Component policy, no
occurrence, the first sketch, extrude and body the root's, a new component
refused, saved and opened again, still empty for an import; the projects'
file of it; Hybrid and Assembly; a design of the earlier
Component layout opened as saved and recognised; closed files of each
preset, a custom root, a Component root holding a component, a file
without components, files that are not designs; a Hybrid root with its own
block switched to Component in one undo step; a Hybrid design with two
components whose root does not fit Component) and `policy_tests.rs`.

### A project's policy and presets

A design policy ([Design policy](#design-policy)) belongs to
each owner of one design. A project can add a policy of its own for its
designs, and a user can save presets of their own besides `hybrid`,
`assembly` and `part` (`core/model/src/project_policy.rs`).

**Own presets.** An own preset is a set of the nine settings saved under a
name: at most 80 characters, no control characters, never a built-in
preset's id or label (`hybrid`, `assembly`, `part`, `defaults`, `Hybrid`,
`Assembly`, `Component`, `Custom`, in any case). The application keeps
them (the user's own) and hands them to the model for the whole process
(the bridge's `set_own_design_presets`, a JSON list of `{name, policy}`;
`project_policy::set_own_presets`). Wherever a preset is named, an own
preset's name (in any case) is taken too: `set_policy`'s and the `policy`
query's `preset`, `create_component`'s `policy`, the projects'
`new_design`'s `preset` and the bridge's `new_design_document_with`. The
project's stored presets are looked up first, then the user's. The
`policy` query's and `set_policy`'s `policy` gain `own_preset`: the name
of the own preset whose settings it has exactly, or null; the `policy`
query's `presets` lists the own presets after the built-in ones, each with
`own: true` and its `policy`. A new design of an own preset is the root
alone, active, with its settings (as Assembly and Component start); an own
preset with exactly a built-in preset's settings starts as that one.

**A stored name a built-in preset took later**: an own
preset saved before a built-in preset got its name (`Drawing` and
`Drawing Only`, since the built-in `drawing`) is not refused
with the whole list when it is read back as stored: it is kept as
`<name> (own)` (`<name> (own 2)` and on when that is taken), with its
settings, and the rest of the list as it was
(`project_policy::stored_presets_from_json`). The user's own presets as
the application saved them go through the bridge's
`read_own_design_presets`, which answers `{"renamed": [{"from", "to"}]}`
so that the application saves them under the new names and says it once;
a project's marker is read the same way
(`ProjectPolicy::from_stored_json`): its `default` and `allowed` naming
the old name name the new one, and `project_settings`' `problems` says
`in the design policy, the own preset Drawing is now named Drawing (own):
Drawing is the name of a built-in preset` until the policy is saved again
(`set_project_policy` takes it so too). A name given now
(`set_own_design_presets`, `set_project_settings`) is still refused.

**A project's design policy** is a shared setting of the project,
`design_policy` in its marker (`project_settings`, `set_project_settings`,
`mitcad-cli project settings`), recorded as a version when it changes
(`Change project settings: design policy Assembly, enforced: Assembly or
Component`; `design policy off`):

```json
{"design_policy": {"default": "assembly", "enforced": true,
                   "allowed": ["assembly", "part"],
                   "presets": [{"name": "Sealed parts", "policy": {"components": false, ...}}]}}
```

- `default`: the preset new designs start with, a built-in id (`defaults`
  read as `hybrid`) or an own preset's name.
- `enforced` (default false). Soft: the policy is only the template of new
  designs. Enforced: `allowed` lists the presets the roots of the
  project's designs keep within (default: the default preset alone; the
  default must be one of them).
- `presets`: the own presets the policy names, by value: an own preset of
  the user named in `default` or `allowed` is stored with its settings, so
  that everyone who opens the project gets the same policy without having
  the preset. Presets nothing names are not kept.

`set_project_settings` merges it field by field; null turns it off. A
marker with a policy that cannot be read (an unknown preset, the default
not allowed) turns it off with a problem.

**Enforced: the root of each design.** A root's policy fits when it is
within an allowed preset: it allows nothing the preset does not (it may be
stricter; without sketches the first sketch's own attachment is not
compared, as for the `assembly` preset). A change of the root's policy is
refused when the new root does not fit, is not at least as strict as
before, and is not nearer to the allowed presets than before (counted as
the settings it allows beyond the nearest allowed preset). So a design
that does not match yet (made before the policy, copied into the
project, saved into its folder) stays as it is and accepts only changes
toward the policy. The refusal names what the change would allow: `The
project's design policy allows only designs of the Assembly or Component
presets: this change would allow sketches in the root, which the Assembly
preset does not.`, with `This design does not match the policy yet, so
only changes toward it are accepted.` for such a design. Components inside
a design keep policies of their own and are not held. The check is in
`Document::check_policy`, which every change goes through (`apply_with`,
moves, previews), also while the design policy's own checks are off (a
paste); an importer that suspends the checks replays a file as it is.

The model knows no project: the document is given its project's policy.
Opening a design file (`Document::load_design`, `from_json_at`, the
bridge's `load_design` and `load_document_at`) reads it from the marker
of the project the file is in; the application gives it again after Save
As and after a change of Project Settings (the bridge's
`use_project_policy(path)`).

| Command | Fields | Result |
|---|---|---|
| `set_project_policy` | `policy` (the project's `design_policy`, or null: none) | as the `project_policy` query |

`set_project_policy` is the application's (class `Internal`: an MCP
client cannot change the project's rule); it is no undo step and changes
nothing in the design.

| Query | Fields | Result |
|---|---|---|
| `project_policy` | | `policy` (the project's design policy with its `summary`, `Assembly, enforced: Assembly or Component` or `Assembly (soft)`, or null), `preset` (the root's: a built-in id, an own preset's name, or null), `preset_label`, `fits` (false only for a root that does not match an enforced policy) |

The `policy` query of the root under a project's policy adds
`project_policy`: `enforced`, `default`, `allowed`, `allowed_text`, `fits`
and `refusal` (why the settings asked would be refused, or null); each of
its `presets` has `project_allowed` and `project_refusal`.

**New designs in a project** (`new_design`): without `preset` an empty
design starts with the project policy's default preset (a design given
whole as `text` keeps its own policy); a `preset` an enforced policy does
not allow is refused: `The project's design policy allows only designs of
the Component or Assembly presets: a new design cannot start as Hybrid.`
MCP's `document_new` makes its design with `new_design` without a preset,
so with the project's default.

**The designs that do not match** (`design_policy_report`, a command of
Local and Cloud projects): `policy` (with its `summary`, or null),
`designs` (how many design files the project holds), `not_matching`,
`designs_not_matching` (each `path`, its root's `preset` and
`preset_label`; sorted by path, at most 1000 named) and `unreadable`
(`path`, `problem`). Soft or no policy: none. Nothing is rewritten.

**Undo and redo under an enforced policy**: [Undo, revisions and the
saved state](documents.md#undo-revisions-and-the-saved-state).

**`create_component`'s `policy`** takes, besides the built-in presets and
the user's own, the presets the project's design policy stores by value,
by name in any case, as `set_policy` and `new_design` do; the
new component's policy is not held by the project's policy.

Not held: designs linked from another project or a library keep their own
policies; a design policy grants or refuses no access.

Tests: `project_policy_4973_tests` (`model-tests/assembly`: soft,
enforced, a design that does not match, own presets of the project and of
the user), `project_policy_5176_tests` (`model-tests/assembly`: an undo
and a redo refused where they would loosen an enforced root and taken
otherwise, a design that did not match going back to how it was, soft and
no policy, `create_component` with a preset the project stores),
`design_policy_4973` (`core/vcs`: `new_design` with and without a
preset, the version, the report, a reopened design, a clone).

## Saved explicit cut scopes

A saved `cut_scope` with `"type": "explicit"` (Extrude, Revolve, Combine
and Pocket Insert cuts) reads only what it names when the design is
recomputed: the bodies of the components it includes, and of the
assembly whether each named place (the context, the included
occurrences, the occurrences of its picked and excluded bodies) still
places its component and is placed at the cut, whether an included
occurrence of another component is machined in this assembly only
(linked or placed more than once, *Assembly cuts*) with the pieces
earlier cuts left there, and where each such occurrence lies against the
context, unless the cut keeps a frame for it. Nothing else of the
assembly is read. A cut that includes its own component alone therefore
keeps its result, as a cut without `cut_scope` (Local Bodies) does, when
other occurrences move (a drag, Drive Joint, a motion study), when its
own occurrence moves with its bodies, and when components it does not
include are added, placed again or changed; a cut that also includes
another part is evaluated again when that part moves against its own,
not when both move together. Changes of the tool (its sketch, extent and
parameters), of the included components' bodies, and of their identity,
availability, sharing or linking evaluate it again.

The open command's preview of the feature (`preview_edit`, `preview_add`)
finds every component the cut reaches, so that its `cut_targets`
report lists the components that are not included, unchecked; its cut is
the same. That preview's result reads the whole assembly, so it serves the
preview only: the command's OK evaluates the cut once more
with the scope's own reads, and a drag's release, a Drive Joint edit, their
undo and redo, and a design opened with its results from the result store
keep the cut and the features after it in its component. An `automatic` scope reads the whole assembly. Where
other components define the extent, every discovered body is read: a
side To Next ends at the first body of any component, and a Hole is
sized and shaped by all of them. A side through all of an explicit scope
is bounded by the included bodies, which it goes through entirely.

The app starts a new sketch-based Extrude or Revolve Cut of a part in an
assembly with such a scope, its own component alone included
(`app/COMMANDS.md`, *A part's new cut starts with its own component*).

Code: `core/model/src/features/extrude_scope.rs` (`CutScope::discover`,
`discover_every`, `ScopePlaces`, `scope_key`), `recompute.rs`
(`Read::CutScope`, `Env::lists_targets` set for the previewed feature),
`extrude.rs` (`scope_discovery`), `hole.rs`. Tests:
`core/model-tests/features-extrude/src/explicit_scope_cache_4588_tests.rs`
(the mock kernel: an owner-only cut reused when other parts and its own
occurrence move, evaluated again when its body or extent changes, its
preview listing the other parts unchecked; symmetric, Through All and
Through All both ways likewise; To Next evaluated again when a part in
its way moves; a cut including another part evaluated again when that
part moves against its own and reused when both lie as they lay, and when
that part becomes shared; a revolve cut; the scope kept through save and
reopen), `cli.explicit_cut_drag_reported` (the reporter's design with the
real kernel) and `core/model-tests/joints/src/drag_keeps_part_results_5464_tests.rs`
(a pinion's own cut, made through its preview, and fillet after a rack and
pinion's joints: a drag, its undo and redo and a Drive Joint edit evaluate
none of them, also right after reopening with the result store).

## Step times in the logs of slow tests

<!-- mcp: internal -->

The tests of reported designs that take minutes say in their logs which
step took the time, in every run, with no run of its own to measure it:

- `timed_run` (`tools/cli/reported_designs.py`) reads mitcad-cli's
  standard error line by line as it comes and prints the steps of a kernel
  trace that took a second or more (`step taper-trace: draft: 120.4 s`,
  the slowest eight, the time from a step's line to the next line). The
  trace lines are taken out of the output the test reads, as the
  `Timing` lines are. `cli.taper_many_edges_reported.<case>` runs with
  `MITCAD_TAPER_TRACE`, which also names the taper built from the
  leaned planes and the explanation of a failed draft.
- Reading or inserting a circuit board, with `MITCAD_LOG_TIMING`, writes a
  `Timing board <step>: <ms> ms` line as each step ends: the file read, the
  outline and its holes, each copper, silkscreen and mask layer, the
  components with their 3D models, and in Insert Board the design built and
  placed. `core.board_layers.reported` prints them and the features of a
  second or more, its whole standard error in `steps.log` in its work
  folder.
- `cli.sheet_rim_dressup_reported.picks` is two ctests,
  `.chamfer_picks` and `.fillet_picks`: the Chamfer and the Fillet with
  Tangent Chain off are independent of each other (about 185 and 70 s).

A tapered extrusion whose draft comes out invalid and whose walls meet or
vanish within it is explained by where the taper closes the profile,
worked out once: the error takes the closure already worked out. Where
the taper closes the profile, the pairs of the profile's edges whose
boxes lie farther apart than the walls can close within the extrusion are
not measured exactly.

Code: `timed_run`, `print_slow_steps` in `tools/cli/reported_designs.py`;
`BoardSteps` in `core/model/src/document/board_design.rs`; `taper_closure`,
`taper_failure`, `tapered` in `geometry/src/sweep.cpp`. Tests: the six
tests above, their expectations unchanged.

## Classes of commands and queries

<!-- mcp: internal -->

Every command, query and feature type of this API has a class
(`classes.rs`): what it works on besides the document's data. External
clients allow and refuse by the class, not by lists of names of their
own: the MCP server (`docs/mcp.md`, headless and live) runs the **model**
class and refuses the others.

| Class | What | Commands and queries |
|---|---|---|
| model | the document's own data | every feature type (`add_feature`, `edit_feature`), the sketch commands but `sketch.import_dxf`, parameters, bodies' attributes, components, joints, configurations, views, analyses, groups, policy, `undo`, `redo`, `merge_undo`, `recompute`; every query but those below |
| file IO | reads or writes files | `import_file`, `export`, `export_sketch`, `export_flat_pattern_dxf`, `export_bend_table`, `export_drawing`, `export_script`, `export_quote_package`, `export_wing_production`, `sketch.import_dxf`, `insert_component`, `update_links`, `mark_saved` (the design file's saved state); the queries `dxf_info` and `compare_step` |
| remote | the library resolver's repositories | `update_library_parts` |
| internal | the application's own workflows | `begin_command`, `restore_command`, `discard_command` (a command panel's checkpoints), `clear_cache`, `run_script` (a script or macro as one undo step) |

Three commands are classified per call (`classes::command_class_with`):
`create_appearance`, `edit_appearance` and
`set_render_settings` are file IO by name, because a texture or an
environment image may be read from its path, but a call that names no
file is the model's own and MCP runs it. A texture reads a file when its
base colour image or one of its maps has neither `data` nor
`"embedded": true`; a texture that is null or left out reads none;
`set_render_settings` reads a file when `environment.image` is a path
(null clears it). `classes::file_path_read(request)` gives the path, which
the MCP server names in its refusal.

`api::classes::command_class(name)`, `query_class(name)` and
`feature_class(type)` give the class (none for a name the API lacks);
`external_command_allowed` and `external_query_allowed` are the model
class. A `cache` query with `disk` also reads the result store's files: the
MCP server refuses that form. `insert_component` with `library` and no `path`, `base`,
`copy_into_project` or `parts`, and `mount_preview` likewise
(`query_class_with`), are `model`: a library not installed is refused
(`uninstalled_library`). The module's tests read the command and query
names from the API's own enums and fail for one without a class, and for a
classified name the API does not have.

## Adding to the API

<!-- mcp: internal -->

- A feature type: a module in `core/model/src/features/` with its
  definition struct (generic over the value form `P`), `map_params`,
  `FeatureInfo` and `Evaluate`, and one line in `feature_types!`
  (`features/mod.rs`). Its serde form is then its command and file form;
  the dispatch, the cache, undo, preview and the design file need no
  change. Add its section under [Feature definitions](#feature-definitions).
  When every value maps under its field's name, `map_params!`
  (`features/mapping.rs`) writes `map_params` from the list of
  all fields, each `clone`, `copy`, `param`, `option`, `map` (a type with
  its own `map_params`), `with(helper)` or `phantom`, in the order the
  values are visited (parameter numbering depends on it); a mapping with
  other slot names or prefixes is written by hand.
- Patterns and mirrors of features: `FeatureInfo::tool_use()` returns the
  operation and participants of the tool body the feature leaves in
  `FeatureOutput::tool`; without it a feature cannot be patterned
  (extrude, revolve, hole, sweep, loft, pipe, coil, helix, rib, web and
  the primitives have it). `Evaluate::placed_tool(ctx, feature,
  placement)` optionally rebuilds the tool with the feature's own
  placement moved by a rigid transform, faces named after `feature`, for
  `adjust` (the primitives and the extrusions whose end depends on bodies, a body face's too: its face, on its body before the extrusion, moved with the copy); without it the stored tool is moved. Reading
  another feature's tool goes through `EvalContext::feature_tool`, which
  the recompute cache tracks by the version of that feature's result.
- A kernel operation: a `Kernel` method with a default
  `Err(KernelError::Unsupported(…))` (`kernel.rs`), a family bridge in
  `core/ffi-kernel/src/kernel/` with its C++ half in `core/cpp/bridge/`, and the
  geometry in `geometry/src/<family>.cpp`.
- A command or query: a variant of `Command` or `Query` in `mod.rs` (or
  of a family's command enum), a line in the tables above, and its class
  in `classes.rs` (see [Classes of commands and
  queries](#classes-of-commands-and-queries); a test fails without one).
  The enums are declared with `named_enum!` (`api/dispatch.rs`), each
  variant with its name on the wire before it (`"add_feature" =>
  AddFeature { … }`), which gives the variant its serde name and the
  enum its list of names, `NAMES`. A family of commands
  with an enum of its own (components, joints, sketches, …) is one row of
  its subject's `families` in `core/model-api/src/parts/<subject>.rs` (its
  names and the method that runs it), and a query of a subject with a file
  there has its arm in that file's `answer` and its name in the file's list;
  every other name goes to `Command`, whose error for an unknown name
  lists its commands. A test checks that every name reaches its own
  family and that no name is in two lists.

## The reference in parts over MCP

<!-- mcp: internal -->

This reference is about 1 MB, more than an agent's context. The MCP
servers (headless and live, `docs/mcp.md`) give it in parts through the
read-only tool `model_reference`, parsed from this file in
`core/mcp/src/reference.rs`; the resource `mitcad://reference/commands`
holds all of it as agents see it (below).

| Arguments | Result |
|---|---|
| none | `topics` (the topic files' titles), `contents` (each topic with the `##` headings of its sections), and `queries`, `commands`, `features`: the names MCP permits |
| `topic` | a topic's contents: the `##` and `###` headings of its sections and their subsections |
| `section` | one section with its subsections, found by its heading, a name its heading lists (`split_body`) or a part of its heading |
| `query`, `command` | its entry: the rows of its tables (tables whose first column is `Query` or `Command`, or a row whose first cell is ``command `name` `` or ``query `name` ``), with their headers and the headings above them; else the section that describes it in prose. With `section` and `path`, `brief`, `also_in`, and a command's JSON Schema (`schema`) where one exists |
| `feature` | the section of the feature type: the heading that lists it, or the section of its first example definition (a code block with `"type": "<name>"`), and that `example` |
| `search` | the headings and the lines that contain a text, each line's headings and an excerpt |

Each answer holds at most 64 kB of text; a longer one gives
`next_offset` for `offset`. The contents and a topic's contents turn to a
new page before that, with 8 kB left (`CONTENTS_LIMIT`), so no heading
has to be shortened for room. A `section` or `feature` answer is brief by
default: the heading, the first code block, the tables, and
each paragraph and top-level list item up to 800 bytes (cut after a
sentence), without nested list items, later code blocks, the
subsections' texts (their headings are listed) and parenthesized issue
numbers; `"extended": true` gives the whole section. So that the brief
form keeps what matters, put a field's meaning in the first sentences of
its top-level item and details in nested items or subsections. So that
the tool finds things, keep to the
forms it reads: a feature type's section is a `###` heading that names
the type (`### rib, web`, or a list after a colon) or has an example
`{"type": "<name>", …}`; a command's or query's row is in a table whose
first header cell is `Command` or `Query` and names it in backticks in
its first cell.

**A command's or query's entry** (`Reference::item_entry`):
the rows of its tables when it has any; else the section that describes
it, the one whose paragraphs, list items and code blocks name it most (a
JSON example `{"cmd": "<name>", …}` or `{"query": "<name>", …}` counts
three, a backticked name in prose one). That section comes whole up to
16 kB; a longer one gives its blocks that name it, with the paragraph
ending in a colon that introduces an example, the examples and lists such
a paragraph introduces, and the paragraph after an example. The answer
says `section` and `path`, and `also_in` the other sections that name
it. `"extended": true` adds what the other sections say of it (for rows:
every paragraph and example elsewhere that names it; for prose: the whole
section first). `brief: true` says that `extended` gives more; a cut for
size is `truncated` with `next_offset`, both in `note`. A command
described only in prose gets a complete answer this way, so keep its
fields, result and example in one section.

**Commands' JSON Schemas** (`core/mcp/src/schemas.rs`): a
command lookup adds `schema`, a JSON Schema (2020-12) of the command's
fields with their types, enums, units, defaults, alternatives and
examples, and a feature definition's types and where their fields are,
for the commands `schemas.rs` lists (the contents name a permitted
command without one in `commands_without_schema`) and only when the server
permits the command. `x-mitcad-server` and
`x-mitcad-restrictions` say the server's restrictions (live or headless,
undo and redo alone, the array's `as` and `ref`). They are given on
demand only: the tool listing stays short. The test
`core/model-tests/api/src/mcp_schema_tests.rs` checks each against the
fields the API reads (the field list of its unknown-field error, its
missing-field errors and its examples); a field added to such a command
needs its schema too. Every command MCP permits has one: the sketch
commands (`core/mcp/src/schemas/sketch.rs`) and the others, one module
per family under `core/mcp/src/schemas/`. A
new permitted command needs a schema in its family's module, which that
test requires; `UNPROBED` there names the commands whose
fields the API reads only after looking at the design (`link_gears`,
`edit_render_light`), whose examples alone are checked. The schema of a
`sketch.*` command that a drawing sketch takes too lists `sketch` and
`drawing_sketch`, and its `oneOf` says that one of the two is given; the
commands are those of the API's own list (`DRAWING_SKETCH_COMMANDS`).

**What agents see**: the tool and the resource give the
reference without what an agent cannot use, and this file stays as it
is for the developers:

- A section whose command and query tables name only names MCP does not
  permit, and whose heading and examples name no permitted feature type
  (Files, Version history, Projects, Edit locks, …), is left out of the
  contents, the sections, the rows, the search and the resource. Its
  subsections go with it, except one that names permitted names of its
  own. A command or query asked for that only such a section describes
  gets "not available through MCP" with the permitted names.
- A section about how the code works inside, not the API, is marked by
  the line `<!-- mcp: internal -->` as the first line under its heading
  (a Markdown comment, which the rendered document does not show). It is left out
  the same way. Mark new sections of that kind (caches, workers, how to
  add to the API, how a class of names is chosen).
- Headings lose their issue numbers: `## Linked designs read again while
  open` is shown as `## Linked designs read again while
  open`, and `section` finds it by either.

`mitcad_mcp::reference_losses` names the permitted names whose rows or
sections agents would not find; `core/mcp/src/reference_entries_tests.rs`
checks with the names the backend permits that each has its entry.

The names come from `api::classes`: `external_queries()` (the model
class), `external_commands()` (the model class, and the commands that
are the model's own in some form: `create_appearance`, `edit_appearance`,
`set_render_settings` without a file, `build_place`, `build_connect`,
`build_panel`, `build_swap_fasteners` with a source of the design) and
`FeatureDef::TYPE_NAMES`. The MCP server's errors name the same lists:
an unknown query or command lists the permitted ones, and a refused
command that misses a field gets the section of its feature type, or its
command's rows, in `reference` (`docs/mcp.md`, "Transport, errors and
limits").

## The generated API reference

<!-- mcp: internal -->

The API reference for people (`tools/api-reference/README.md`, published as
<https://mitcad.org/docs/api/>) is made from this file as MCP's agents
see it, with the commands' JSON Schemas (`core/mcp/src/schemas.rs`) and
the names `model_reference` lists (`core/mcp/src/api_reference.rs`): a
page per command, query and feature type, the overview from the
sections *Commands*, *Queries*, *Preview*, *Undo, revisions and the saved
state*, *Values*, *Identities and names*, *References to geometry* and
the two on errors, and a topic page per `##` section. This section is
internal, like every section marked so, and is not on those pages.

What writers of this file get there:

- Ticket references and file and test names in parentheses are taken
  out; a sentence of history (`Before, …`, `since mitcad#…`), about tests
  (`Tests: …`), about OCCT and its patches, or that names a ticket, a
  file or a test in its running text is left out, and listed in the
  generator's report. Say what the API does in sentences of their own,
  and keep the history and the tests in sentences apart from them.
- A command's page takes its purpose, fields and examples from its
  schema where it has one, else from its table row (`Fields`: each
  backticked name a field, `(optional)` and `default …` read). A query's
  or a command's example is any code block or inline code that is its
  JSON (`{"query": "measure", …}`); one without any is listed as a gap.
- A feature type's fields are the top-level list items of its section
  that start with backticked names (`` - `profiles`: … ``), its example
  the section's first definition of the type.
- `core.mcp` fails when a page still names a ticket, history, a file or a
  test, when a link finds no page, or when a command, query or feature
  type `model_reference` lists has no page.

## Progress and cancellation

<!-- mcp: internal -->

A document can be given a `RecomputeMonitor` (`Document::set_monitor`,
`core/model-base/src/monitor.rs`), shared with another thread that shows the
progress and may cancel. Every recompute then reports to it and checks
for a cancel before each feature before the marker. The bridge gives it
to C++ as a `JobControl` (`core/ffi/src/jobs.rs`). Threading and the
application's worker:
[docs/architecture.md](../../../../docs/architecture.md#application).

| Rust | Meaning |
|---|---|
| `RecomputeMonitor::cancel()`, `is_cancelled()` | ask the computation to stop; it stops before the next feature, or when the evaluation running now returns, which the kernel's long operations cut short. A monitor stays cancelled: a new job takes a new one |
| `progress()` | `position` (the features before the one computed, shown as `position + 1` of `total`; `total` when done), `total` (features before the marker), `evaluated` (evaluations kept in the cache so far, in all recomputes of the job), `feature` (the name of the feature evaluated last; a cache hit leaves it), `cancelled` |
| `set_test_delay(ms)` | for tests: each evaluation takes `ms` longer, in 10 ms steps that end on a cancel |
| `cancel_after(n)` | for tests: cancel once `n` evaluations were kept, as between two features |
| `ask(question)`, `question()`, `answer(answer)`, `take_answer()` | a question the job puts to its user (one line; the `.f3d` import's `retry_bodies` `ask`): the thread that shows the progress finds it with `question()` until it answers; the job takes the answer once. A new question drops an answer not taken |
| `cancel_because(reason)`, `cancel_reason()` | cancel for a reason rather than on the user's request (the memory guard of model commands, `monitor::memory_guard`); the first reason stays, a monitor the user cancelled first takes none, and a monitor within others has their reason. The bridge's command then fails with the reason instead of `the computation was canceled`, and `JobControl::cancel_reason()` gives it to C++ (empty otherwise) |
| `Document::try_recompute`, `try_undo`, `try_redo` | fail with `ModelError::Cancelled`; `recompute`, `undo` and `redo` stay for callers without a monitor (a cancelled `undo` gives None, a cancelled `recompute` keeps the last results) |

| C++ (`mitcad_bridge/lib.h`) | Meaning |
|---|---|
| `new_job_control()` | a `rust::Box<JobControl>`, one per job |
| `JobControl::cancel()`, `is_cancelled()`, `set_test_delay(ms)`, `set_test_cancel_after(n)` | as the monitor's (`cancel_after` the last one); both threads may call them at once |
| `JobControl::progress()` | a `JobProgress {position, total, evaluated, feature, cancelled}` |
| `JobControl::question()`, `answer(text)` | the job's question waiting for an answer (empty when none) and the answer (`keep` or `replace` for the `.f3d` import's) |
| `Document::attach_job(control)`, `detach_job()` | the document's recomputes report to the control until detached |

- A cancelled computation rejects what ran it with `the computation was
  cancelled` (`Cancelled::MESSAGE`, `ModelError::Cancelled`): a command
  (`recompute`, `undo` and `redo` too), a `preview`, the `update_links`
  of an opened design. The document stays as it was: the definition
  state, the undo and redo steps, the revision, the results of the last
  recompute and `recompute_count`. The exception is `import_f3d` with the
  timeline, which a cancel stops early with what it imported ([.f3d
  import with the timeline](import-export.md#f3d-import-with-the-timeline)).
  A command made of several steps (Convert Threads, an insert as a copy of
  chosen parts, Extract Contours, a frame with its fasteners) goes back to
  its start whichever step was cancelled or refused, the Redo steps there
  before it included, and leaves none of its steps for Redo
  (`Document::all_or_nothing`; `back_to_start` for a command whose steps do
  not run on the document alone, `take_back_to` for an import's tries). The
  state before is then computed without the cancelled monitor: its results
  are in the cache.
- A cancelled preview leaves no preview (`preview_body_shape` is null).
- An array of commands stops at the cancelled one as at any error
  (`commands[2]: the computation was canceled`); the commands before it
  stay done.
- Results evaluated before the cancel stay in the cache, so trying again
  continues where it stopped. An evaluation that returns after the
  cancel request is not cached.
- Inside an evaluation: a recompute with a monitor runs each evaluation
  through `Kernel::interruptible(monitor, ...)`. The OCCT kernel
  (`core/ffi-kernel/src/kernel/cancel.rs`) gives the geometry the monitor as its
  `CancelSource` (`geometry/include/mitcad/geometry/cancel.hpp`) for the
  evaluation's thread; booleans, fillets and chamfers, sweeps, lofts,
  shells and offsets, drafts, splits and sewing run with a progress range
  whose user break asks it, and the geometry also asks between its own
  steps (`throw_if_cancelled`); a stopped operation throws `Cancelled`
  ("the operation was canceled"). OCCT's checker (`BRepCheck_Analyzer`)
  cannot be stopped. Without a monitor nothing stops early.
- A kernel call that does not return: the
  kernel calls whose OCCT algorithm does not look at its progress range
  everywhere run on a thread of their own
  (`core/ffi-kernel/src/kernel/abandon.rs`): fillet, chamfer, shell,
  offset_face, thicken, offset_surface, sweep (solid, along guide
  surfaces, of a body face, and surface), pipe, coil, helix, loft (solid
  and surface), a modelled thread (thread, and a hole's modelled thread:
  its grooves are OCCT's pipe shell), delete_face (OCCT's
  defeaturing heals the body), the
  bodies built from their boundaries (the IFC import's breps, healed by
  OCCT's ShapeFix) and a tapered extrusion's tool (an extrude whose side
  leans, of sketch profiles or of a body's face: the profile offset in its
  plane, the draft and the sewing of the leaned walls; an extrusion
  without a taper runs on the evaluation's thread; a tapered one is given
  up on a cancel only, not at the time limit below, since a tapered
  outline of hundreds of segments whose walls meet takes minutes and
  computes), and move_face and the booleans (join, cut and intersect, of an
  extrude as of a combine, unions, and the joins of a pattern's copies),
  given up on a cancel only as well, since one of large bodies takes minutes
  and computes, as is a hole's tool. A cancel gives it up within 10 ms,
  however long OCCT would go on computing; the command is rejected as
  above. A call that runs longer than the kernel's time limit is given up
  too, monitor or not (`mitcad-cli` as well), and the feature fails with
  `the geometry kernel did not finish within N s; the operation was given
  up`; that failure is the feature's result like any other, and the
  features after it are computed. A shell that had failed one way by then
  and was trying another (its offset failed, its cavity still computing)
  fails with that failure instead, its words and its places, the time in
  its detail. The limit is 300 s, or the seconds of
  the environment variable `MITCAD_KERNEL_TIME_LIMIT` (0: none; C++:
  `kernel_time_limit()`, `set_kernel_time_limit(seconds)` in
  `mitcad_bridge/lib.h`). A call given up goes on in the background until
  OCCT returns, and its result is dropped; the process then ends without
  its static destructors (`abandoned_imports()`). For tests,
  `MITCAD_TEST_KERNEL_HANG` (seconds; `set_test_kernel_hang`) makes every
  such call but the booleans first wait that long, deaf to any cancel, and
  `MITCAD_TEST_BOOLEAN_HANG` (`set_test_boolean_hang`) every boolean.
- Commands that compute nothing (renames of parameters, comments, named
  views) are not cancelled.
- A document is used by one thread at a time; the other thread may hold
  shapes of earlier results meanwhile but must not read them (OCCT's
  algorithms set flags on the sub-shapes of their inputs, which earlier
  results share).
- The .f3d imports (`import_f3d` with or without the timeline) run
  without the control: they build the document in several steps and are
  not undone as a whole.
- Tests: `core/model-tests/api/src/monitor_tests.rs`, the monitor's own in
  `core/model-base/src/monitor.rs`; `core/tests/test_bridge.cpp`
  (a cancel from another thread, jobs handed between two threads, a
  modelled thread cancelled inside OCCT); `geometry/tests/test_cancel.cpp`.
  A ThreadSanitizer build of `test_core_bridge` (its `bridge` test) (by hand, not in ctest)
  reports the progress read of the feature name: the Rust mutex is not
  instrumented.

## Recompute workers

<!-- mcp: internal -->

`Document::set_recompute_workers(n)` lets a recompute
evaluate the features of independent components on up to `n` threads at
once, each with a fork of the kernel; `1`, the default, evaluates every
feature on the recompute's own thread. The environment variable
`MITCAD_RECOMPUTE_WORKERS` gives every document of the process its
starting value (the ctest `core.model.assembly.workers` runs those
model tests with 4). No JSON command or query sets it, and the
application and `mitcad-cli` leave it at 1.

The recompute cuts the timeline into windows that end at barriers
(joints, rigid groups, constraint sets and motion links; Move, Capture
Position, Joint Origin, Pattern at Points, Component from Bodies, Body
Transfer and any feature that made a component; sketches with driven
dimensions and Bound Length, which write parameters; an extrusion with a
cut scope across components, and a feature whose last result moved
occurrences, measured parameters or gave bodies to another component).
Within a window, each component's features run ahead on a worker, except
a feature that reads other components (links in its definition, or reads
of other components' bodies, placements or results in its last result)
and the features of its component after it, which the recompute
evaluates itself. A feature that changes a body of its own component (a
join, a cut, a fillet) runs ahead too, also when it is evaluated again.
A window runs ahead only when at least two components have a feature
there that the cache likely lacks.

`Document::set_split_components(true)` (false by default) lets the
workers also share out the features of one component: in a window with
fewer components than workers, the features that name one another, or the
same earlier feature that made bodies, form a chain, and independent
chains run side by side. It is done only where every feature of the
component in the window names the bodies it reads (sketches on origin or
construction planes without projections; extrusions, revolutions, sweeps,
lofts between sketch profiles, pipes and base features that make new
bodies or name their participants; combines). The `.rvt` import adds its elements this way,
on the threads its budget has free.

The recompute goes through the timeline in order and takes a
worker's result only where the cache would take a stored one (the same
definition, every read the evaluation recorded holding where the
recompute is, the definition's parameter values the same) and the
evaluation succeeded; otherwise it evaluates the feature itself. The
document, results, versions, topological names, statuses, warnings, the
memory cache, the result store's writes and the monitor's progress are
therefore those of one thread. A stop cancels every worker (their monitors
are part of the recompute's) and keeps nothing a worker returned; results
not yet taken count against the memory cache's budget, and before the
cache drops results for its budget the recompute stops the workers and
waits for them, so that it drops what it drops with one thread. Previews, commands
that add base features from shapes (`written_from`) and recomputes on a
worker's thread use no workers. The OCCT kernel installs its crash
handlers on each worker thread (`Kernel::worker_thread`).

Tests: `core/model-tests/assembly/src/parallel_recompute_tests.rs` (two
components at the same time; two chains of one component; a linked feature, a driven dimension's
reader and a moved occurrence's reader waiting for what they read; stops
while workers evaluate and while the recompute waits for one; each against
the same design with one thread).

## Caches

<!-- mcp: internal -->

How the recompute cache and the result store work:
[docs/architecture.md](../../../../docs/architecture.md#the-model).

### Result store

Results of costly evaluations can be kept on disk, so that opening a
design again (or a copy, or an older version of it) does not evaluate
them again. A result's version is a fingerprint of the feature's uid, its
definition and what it read (`core/model-base/src/fingerprint.rs`), the same
in every document and process. Store code and file format:
`core/model/src/store.rs` (module comment).

| Rust | Meaning |
|---|---|
| `ResultStore::new(dir, build_id).with_label(name)` | a store folder; results stored by another `build_id` are not used. The label (the design's file name) is kept with the results written |
| `Document::set_result_store(Some(store))` | recomputes take results from it when the memory cache has none; None (the default) for none |
| `ResultStore::with_quick_results(memory_per_ms)` | quick results (below): stored when their shapes take at most `memory_per_ms` bytes per millisecond of evaluation; None for none. Default `store::QUICK_MEMORY_PER_MS` (128 KiB), None with `MITCAD_STORE_QUICK=0`; `worth_storing(time, memory)` tells |
| `Document::persist_results(min_time)` | writes the results of the last recompute that are not in the store yet: features that succeeded, took at least `min_time` or are quick results worth storing, and whose results the store takes; returns `PersistReport {results, shapes, bytes, quick, failed, errors, time}` (`quick`: of the results, those quicker than `min_time`). A preview's results are not written |
| `store::gc(dir, budget)`, `store::clear(dir)` | `gc` removes the files used longest ago until 80 % of `budget` bytes are used (when more is), and temporary files more than an hour old; `clear` removes all. `GcReport {files, bytes, removed, removed_bytes}` |
| `RecomputeStats::restored`, `restore_times` | the features whose results came from the store in the last recompute, and how long reading each took |

| C++ (`mitcad_bridge/lib.h`; `core/ffi/src/result_store.rs`) | Meaning |
|---|---|
| `Document::set_result_store(dir, build_id, label)` | as above; an empty `dir` for none. `build_id`: `mitcad::geometry::kernel_build_id()` (the shape format, OCCT's and MitCad's versions, the size and time of the running program's file) |
| `Document::persist_results(min_ms)` | JSON `{"results", "shapes", "bytes", "quick", "failed", "errors", "ms"}` |
| `result_store_gc(dir, budget_mb)`, `result_store_clear(dir)` | JSON `{"files", "bytes", "removed", "removed_bytes"}`; any thread may call them |

- Not stored: sketches and construction features, features that move
  occurrences, features that make a curve (also a Move of curves), failed
  features, results evaluated with a parameter
  renamed since (their versions hold the old name). The frames of gears,
  pulleys, printable bearings and shaft splines are stored with their
  bodies, so joints on them hold when the design is opened. A result read from
  the store is in the memory cache afterwards and is not written again.
- Base features are stored too, also those that only bring in bodies:
  bringing a body in reads its B-rep data and derives its
  edges' and vertices' names, which a stored body keeps (a body of
  23 000 faces: 1.4 s to bring in, 0.45 s to restore). Restored results
  whose shapes a recompute unpacks together are unpacked on the
  machine's threads, a result's several bodies too.
- Quick results: a result that took less than `min_time` is
  stored too when its shapes (the bodies it sets and its tool, as
  `Kernel::shape_memory` estimates them) take at most 128 KiB per
  millisecond of its evaluation. Restoring it reads its file and leaves
  the state before it packed, so a run of restored features unpacks only
  its last state, where evaluating the quick feature unpacks the state it
  reads; quick results with large shapes (a move of a large body) are left
  out. On three large designs the quick modelling features were within
  the limit, and their warm recomputes evaluated 107, 75 and 288
  features before and 68, 53 and 143 after (store.rs's module comment
  has the times).
- The store keeps up to four variants per feature uid and definition,
  for different inputs. A file that cannot be read (damaged, cut short, a
  shape the kernel cannot read) is removed and the feature evaluated; a
  file of another build is passed over and replaced when the feature is
  stored again. A hit touches the file's time, for `gc`. Files are
  written to a temporary file and renamed, so programs sharing the folder
  see whole files.
- Kernel: `Kernel::shape_bytes` and `Kernel::shape_from_bytes` (the shape
  with its face names, notes and measured properties; OCCT:
  `geometry::serialize_shape`).
- `mitcad-cli import-f3d <file> --save <out.mitcad> --result-store DIR`
  hands the import's results over the same way, for a following `info` or
  `run --open` of the saved design with that folder.
- `mitcad-cli info <file> --result-store DIR [--persist-min-ms MS]` (also
  `run --open`) opens the design with the store, writes the results
  that took at least `MS` (default 100) and the quick ones worth storing,
  and prints `Result store: restored from store: N, evaluated: M; stored:
  K (B bytes, Q quick); recompute T ms` (T: the recompute's wall time);
  when a linked design was read again, `; linked designs: restored R,
  evaluated E, T ms` follows on the line.
- Linked designs that a document reads take their results from its store
  and write theirs there ([Linked designs and the result
  store](linked-designs.md#linked-designs-and-the-result-store)).
- `Document::hand_off_results(&store)` (the bridge's
  `hand_off_results(dir, build_id, label)`) writes every result of the
  last recompute that a store takes to `store`, however quick, and marks
  none written to the document's own store: the import worker hands the
  import's evaluation over to the application this way, which reads the
  imported design with that store instead of evaluating every feature
  again (app/COMMANDS.md *The `.f3d` worker*).
- `Document::hand_off_and_persist(&store, min_time)` (the bridge's
  `hand_off_and_persist(dir, build_id, label, min_ms)`, JSON `{"handed",
  "stored"}`, each as `persist_results` returns it) does both at once:
  each result is read and compressed once, on the machine's threads, and
  written to `store` and, where `persist_results` would store it, to the
  document's own store.
- Tests: `core/model-tests/api/src/store_tests.rs`, `version_tests.rs`;
  `geometry/tests/test_persist.cpp`; ctest `cli.store_fill`,
  `cli.store_hit`, `cli.store_edit` (the perf model with a store).

### Warm opens: lazy restore and display meshes

Opening a design whose results the store holds.

**Lazy restore.** With a kernel that can make stored shapes later
(`Kernel::shape_unpacker`; the OCCT kernel can), a result found in the
store keeps the shapes of the bodies it sets packed (`Output::changes`,
`Changes::heads` without them) and the body states hold a stand-in under
the stored version; its tool is read at once. The shapes are unpacked
when something reads them: an evaluation unpacks the results that set
the bodies it reads as it reads them (a sketch on a face the
face's body, a join or a fillet its bodies; reading all of a component's
bodies unpacks them all), and the other bodies stay packed (the time it
takes is not the evaluation's); before a joint is applied every body;
at the end the bodies left; and whenever
anything reads the result's changes later (the timeline's history,
`body_before`, a pattern of features). A state the next restored result
replaces before that is never unpacked. Not with recompute workers nor
for a preview. `MITCAD_LAZY_RESTORE=0` reads every result whole.

- A command's answer with `"restored"` also has `"restored_packed"`: of
  those results, the ones whose shapes were never unpacked.
- The `cache` query's `store` adds `deferred` (hits kept packed),
  `unpacked` (of them, unpacked since) and `unpack_ms`, and
  `display_meshes`: `lookups`, `hits`, `faces`, `read_bytes`, `read_ms`,
  `writes`, `write_bytes`, `write_ms`; its `disk` adds `display_meshes`
  {`files`, `bytes`}; `last_recompute` adds `restored_packed`.

**Display meshes.** The application keeps each shown body's display
triangulations (the final tier's, `app/framework/DisplayMeshes`) in the
store beside the results, under the body's version and the meshing
options (`.mms` files, `store.rs`). `gc`, `clear` and the store's size
count them.

| Rust / C++ | Meaning |
|---|---|
| `ResultStore::write_display_mesh(kernel, version, options, shape)` | writes `Kernel::display_mesh_bytes` of a shape meshed for display to the end; the file's bytes |
| `ResultStore::restore_display_mesh(kernel, version, options, shape)` | `Kernel::restore_display_mesh` of what is stored for that version and those options: the faces given a triangulation, None when there is none (another build, other options, another shape: nothing written) |
| `Document::restore_display_meshes(request)` (bridge) | `{"bodies": [uids], "options": "…"}`: each body at the marker takes what the store keeps for its version; JSON `{"restored": [uids], "faces", "bytes", "ms"}` |
| `Document::persist_display_meshes(request)` (bridge) | the same request: writes the bodies' display meshes; JSON `{"stored", "bytes", "failed", "errors", "ms"}` |

OCCT: `io::triangulation_bytes` and `io::restore_triangulations`
(`geometry/io/include/mitcad/io/mesh_store.hpp`): each face's nodes,
parameters, triangles, deviation and meshing parameters and its edges'
polygons, checked against the face (its surface's kind, its edges and
their end points) before anything is written. Tests:
`store_tests.rs` (`a_state_replaced_before_anything_reads_it_is_not_unpacked`,
`an_evaluation_reads_the_restored_shapes_unpacked`,
`display_meshes_are_kept_for_the_body_s_shape`), ctest `geometry.io`
(`test_display_mesh_bytes`), `app.preview_meshing` (`testWarmOpen`).

### Memory cache and diagnostics

`Document::set_memory_budget(Some(bytes))` (the bridge's
`set_memory_cache_budget(megabytes)`, 0 for none) limits the estimated
size of the memory cache's results: `Kernel::shape_memory` of each
result's shapes (OCCT: `geometry::memory_estimate`; parts shared with
other results are counted with each), a sketch's regions and what it
read. Beyond it the results used longest ago go, except those the
document's results and its preview hold; with a result store they come
back from there. Each feature keeps at most eight results whatever the
budget; without a budget (the default) nothing else goes.

| Command / query | Fields | Result |
|---|---|---|
| `clear_cache` | | drops the cached results the document's results and preview do not hold: `results`, `bytes`. No undo step, the revision stays |
| `cache` query | `disk` (default false: also read what the store's files hold) | `memory`: `bytes`, `budget` (null for none), `used` (bytes / budget), `results`, `features`, `lookups`, `hits`, `misses`, `restored` (from the store), `evicted`, `evicted_bytes`, `by_feature` (`uid`, `name`, `type`, `results`, `bytes`; the largest first), `by_type` (`type`, `features`, `results`, `bytes`); `store` (null without one): `dir`, `build_id` and what the stores of this process did: `lookups`, `hits`, `misses`, `damaged`, `other_build`, `read_bytes`, `read_ms`, `writes`, `write_bytes`, `write_ms`, `write_errors`, and with `disk` its `disk`: `files`, `bytes`, `other_builds` {`files`, `bytes`}, `damaged`, `by_document` (`document`, `features`, `results`, `bytes`), `by_feature` (`document`, `uid`, `name`, `type`, `results`, `bytes`), `by_type`, the largest first; `last_recompute`: `evaluated`, `restored`, `cached`, `evaluate_ms`, `restore_ms`, `features` in timeline order (`uid`, `name`, `type`, `source`: `evaluated`, `store`, `cache`, `suppressed` or `rolled_back`; `ms`: how long it took now; `evaluated_ms`: how long its evaluation took) |

The bridge's `query` adds to the `cache` answer `process`: `resident`,
`peak_resident` and `heap` bytes (`geometry::process_memory`, OCCT's
`OSD_MemInfo`). `mitcad-cli info <file> --diagnostics` prints it
(`Cache: {...}`, with `disk`). Tests: `core/model-tests/api/src/cache_tests.rs`,
ctest `cli.store_diagnostics`.


## Dependencies of a design object

| Query | Fields | Result |
|---|---|---|
| `dependencies` | `of`: one object, `{feature}`, `{body}`, `{parameter}`, `{component}`, `{occurrence}` (a path from the root, `O1/O3`, or its names), `{origin: "xy"\|"xz"\|"yz", component}` (the root when left out), `{cam_setup}` or `{cam_operation}` (its id) or `{node}` (a node's key from an earlier answer); `direction` (`both`, the default, `parents` or `children`); `impact` (`edit` or `delete`); `limit` (the branches a tree lists at most, default 500) | `{of, placement, parents, children, truncated, nodes}`, with `impact` when asked. Read-only: no undo step, no recompute, no file read |

What an object is made from (its parents) and what is made from it (its
children), followed both ways, to see what a change affects before it is
made and to trace a failure back to its cause.

The design's dependencies are direct edges from a parent to a child, each
with its `reason`:

- `plane`: a sketch's plane (a face, a construction plane, an origin
  plane);
- `projection`, `sketch_projection`: a sketch's projection of the parent's
  face, edge, vertex, curve or construction geometry, or of another
  sketch;
- `profile`, `path`, `input`: a feature's sketch profile, its path or
  rail, any other input its definition names (a body, a face, an edge);
- `parameter`: a field's or a dimension's value uses the parameter, a
  user parameter or another feature's own (`detail`: its name);
  `formula`: a user parameter's formula uses the parent;
- `cut_scope`: an active cut scope reaches the parent's bodies;
- `used_at`: a feature uses geometry at an occurrence (where another
  component's geometry is, and where the feature's own component is seen);
  `positioning`: a joint, an as-built joint, a rigid group, a constraint
  set, a motion link, a move or a captured position places the
  occurrence; `pattern`: a pattern of components made it; `placement`: the
  occurrence is a placement of the component;
- `link`: a linked component and its base feature are read from the file;
  `assembly_projection`: while a design is edited in place, a sketch's
  projection stays linked to the assembly around it;
- of the CAM, by what its setups, operations and nests pick and use:
  `input`: a setup's body, an operation's pick, a nest's component;
  `stock`, `fixture`, `work_zero`: the setup's stock is the parent's body,
  its fixture is, its work zero or an axis is picked from it;
  `toolpath_pattern`: one of its toolpath patterns goes along or round
  what is picked from it;
  `parameter`: one of its values uses the parameter (a toolpath pattern's
  are its setup's); `setup`: the operation is in the setup; `operation`:
  the operation goes by what another one of its setup cuts (a rest
  machining, a drilling, a deburring, a V-Carve Clearance's V-Carve, as a
  toolpath's fingerprint takes them); `nest`: the setup machines a sheet
  of the nest. A setup without chosen bodies machines them all, so every
  body but its stock and its fixtures is its `input`. A V-Carve's
  clearances are no dependency of it, so nothing leads back to an
  operation.

`parents` and `children` are trees of branches: `{node, reason, state,
branches}`, with `detail`, `body`, and for another component's geometry
`source` and `target` (the occurrence paths the geometry is used at and
the using feature's component is seen at, as the timeline's
`geometry_links` name them) with `source_name` and `target_name`. `state`
is `ok`, `stale` (a projection no longer matches its source), `lost` (a
projection's source is gone) or `broken` (the parent is missing, or a
linked file an importer did not find). A node already on the path from
the selection has `cycle: true` and is not followed again; a node reached
before by another path (a shared input) has `repeat: true`, its branches
listed where it was first reached. `truncated` says some branches were
left out at `limit`.

A branch whose child's definition names geometry on the parent (a
constraint's or a joint's faces, a fillet's edges, the face a sketch lies
on, what a sketch projects) lists it in `geometry`, with `used_by`, the
feature that uses it (the child). A branch that names none (a profile, a
whole body, a parameter, a cut scope, a placement) has neither. Each item
has its `kind`, its names, and `source`, the occurrence path from the root
it was picked at (`O1/O3`; `""` in the root; the placement the feature's own
component is first shown at for its own geometry; left out when that
component is placed nowhere):

- `face`, `edge`, `vertex`: `name` (its topological name) and `body` (left
  out when the definition names none);
- `free_edges`: a surface's open edges: `body`, `opening`, `faces` (only
  those that bound them) and `at` (the one nearest that point), each when
  given;
- `sketch_curve`, `sketch_point`: `sketch` and `name`;
- `datum`: `feature`, construction geometry or an axis or a point a feature
  makes;
- `mount`: `feature` and `name`, a part's mount frame.

A name is one of the body as the feature found it: a filleted edge is gone
from the body the design shows.

```json
{"node": "feature:F2", "reason": "input", "state": "ok", "used_by": "F5",
 "geometry": [{"kind": "face", "name": "F2:import(0)", "body": "F2.b0", "source": "O1"}],
 "branches": []}
```

`nodes` describes every node the answer names, by its key: `feature:F3`
(`name`, `type`, `component`, `component_name` and `placements` for a
component placed more than once, `status`, `message` (the user's message
of a failure), `suppressed`), `parameter:width` (`name`, `expression`),
`component:C1` (`name`, `linked`), `occurrence:O2` (`name`, `component`,
`path`: its first path from the root), `origin:C0:xy` (`plane`,
`component`), `link:C1` (`file`, `external`, `broken`),
`assembly:holder.mitcad` (`file`, `external`: the assembly around a
design edited in place, by its file's name; its base feature stands for
it, and so do the projections linked to it, whatever path from the
design's folder they record) and `missing:F9`
(`broken`: a feature a reference names that the design no longer has),
`cam_setup:1` (`id`, `name`), `cam_operation:2` (`id`, `name`, `type`,
`setup`, `setup_name`, `suppressed`) and `cam_nest:1` (`id`, `name`).
`of` lists the selection's nodes: a parameter of a feature is its feature,
a body the feature that made it, a component its definition with its
features (a change of it reaches every placement), an occurrence that
placement only (`placement`: only what is used at that path).

`impact` is what a change of the selection may affect: `{change, tried,
items, components}`. `items` lists every object below the selection once,
nearest first: `{node, depth, via, loses_input, failing_now, trial}`;
`via` is the nodes between the selection and it, `loses_input` that a
deletion takes one of its inputs (a direct child), `failing_now` that it
fails before the change (a feature; an operation's toolpath is no part of
this). `trial` is what a held preview of an edit of the
selection evaluated: `ok`, `new_error` (with `message`), `still_failing`,
`unevaluated` (the preview left it rolled back or suppressed: no result),
or `not_tried` without such a preview. A path is no result: only `ok`
says something was built. `components` are the components whose objects
are affected, `{uid, name}`.

```json
{"query": "dependencies", "of": {"feature": "F3"}, "direction": "both", "impact": "delete"}
```

Code: `core/model-commands/src/document/dependencies.rs`
(`Document::dependency_edges`, `dependency_start`, `dependency_impact`,
`dependency_tree`), `core/model-commands/src/document/dependency_geometry.rs`
(`Document::dependency_geometry`: what each edge's child names on its
parent), `core/model-api/src/dependencies.rs`. Tests:
`core/model-tests/links/src/dependencies_5752_tests.rs` (a master sketch's
children: its sketches, a local extrusion, a pocket in another component
and a joint, not an unrelated later feature, with a deletion's impact;
the pocket's parents back to the master sketch; two placements told
apart; a failed fillet's parents through its extrusion and sketch to the
lost projection and the master sketch; a joint that closes a circle; a
shared input that does not), `core/model-tests/api/src/dependencies_in_place_5752_tests.rs`
(a projection linked to the assembly during Edit in Place), the unit tests
in `dependencies.rs` (keys, cycles, shared inputs, limits, placements) and
in `dependency_geometry.rs`,
`core/model-tests/links/src/dependency_geometry_7005_tests.rs` (a
constraint's faces of two components' base bodies, one placed twice; a
fillet's edges, a sketch's face, a profile without geometry; a sketch on
another component's face) and
`core/model-tests/cam/src/dependencies_7223_tests.rs` (a sketch, a
parameter and a fixture to the setup and its operations and back, a
deletion's impact, no way back to an operation).
The application's window: app/COMMANDS.md, "Dependencies of a design
object".

## Drawing Only designs

A **Drawing Only** design holds drawings, their 2D
drafting and purchased items, and no model geometry: an electrical or
pneumatic schematic kept with the assembly it is for, linked into that
assembly so that it is not lost in the project, with its own crimps and
ferrules on the assembly's Bill of Materials.

**The preset and the policy.** The preset's id is `drawing` (label
*Drawing Only*), beside `hybrid`, `assembly` and `part`, wherever a
preset is named: `DesignPreset::DrawingOnly`, a new design
(`new_design_document_from_preset`, `new_design_document_with`, a
project's `new_design`), `set_policy` and the `policy` query's `preset`,
the `presets` the `policy` query lists, a project's design policy
(`default`, `allowed`) and `project_policy::BUILT_IN`. A new design of it
is the root alone, active, with `Policy::DRAWING_ONLY`: the nine settings
false and `drawing_only` true. `drawing_only` is a field of the policy
outside the nine settings, as `movement` is: the file and an own preset
write it only while it is true; the `policy` query, the `policies` query
and the `components` query give it always (`policy.drawing_only`), and
`set_policy`'s `policy` takes it (`{"drawing_only": true}`). An owner with
it allows no `sketches`, `features` or `components` whatever those say
(`Policy::allows`): every sketch and feature placed in it is a violation,
construction planes, axes and points and assembly features too (under
`features`), and every component placed in it (under `components`). What
a linked Drawing Only design brings with its link (its base feature, its
sketches and construction geometry read with it) belongs to the link. The
refusal says it in words: "… holds drawings only (its policy): it takes
no sketches, features, construction geometry or components. Add model
geometry in the design the drawings are for, or change …'s policy."

This holds on every route that changes the design, not only the JSON
commands with policy checks on: a direct call, an import into the design
(`Document::drawing_only_refusal`, from `check_policy`), except an
importer replaying a file into a design of its own. A design read as
Drawing Only reads back so (`design_preset_of_text`), and the Design
Policy's presets list conflicts for it as for the others. A policy change
never changes content: a design with geometry switched to Drawing Only
keeps it, listed as violations; a project's enforced policy treats a root
that is not Drawing Only as beyond a Drawing Only preset ("model geometry
in the root").

**Linked into an assembly.** `insert_component` with `link` takes a
Drawing Only design with no component placed in it and no feature that
makes a body, although it has nothing to show: a linked component like
any other, read only, with an empty base feature, the design's policy
and its purchased items, and its link marked as a design without bodies
(`references`), so that opening the assembly, `update_link` and
`update_all_links` read the design again, its purchased items too. A
design of another preset with nothing to link is refused as before ("…
has no bodies to show"). Placed several times, it is one component with
several occurrences; nothing in the design links back to the assembly, so
cycle protection is unchanged.

**Bill of Materials.** A component with the Drawing Only policy, no
bodies and nothing placed in it (`Document::is_drawing_container`) is no
physical part: the `parts_list` query's list view leaves it out, its BOM
Structure is worked out as `Phantom` (so the structured and parts-only
views leave it out), and a drawing's parts list shows no row for it. Its
purchased items count once per placement, in every view and on a
drawing's parts list too (each placement within what the view shows,
whether or not a body of it is seen), one row per article.

**Views of the assembly.** The design's sheets show views of the
drawings of the designs that use it, as linked drawing views
([Linked drawing views](drawing-views.md#linked-drawing-views)) marked
`containing`: `linked_drawing_views` with `file` (this design's own file)
lists, after the linked designs, each design of its project (outside a
project, of its folder and the folders below it) that has a linked
component followed to that file, each once, by its path relative to this
design's folder (`source`), with `design` (its file's name), `file`,
`components` (its components that link this design), `containing: true`
and its `drawings`. Two assemblies that use the design are two sources
with their own paths. `add_linked_drawing_view` takes `containing: true`
with such a `source`: the view is kept with `containing` and no
`component`, found by its path alone within the project
(`Document::using_design_file`), read only and drawn from the file as it
is now, without a link back to it; a file that is gone keeps the view's
place with `error` ("… is not there") until it is back. The design is
worked out for the view without drawing its own linked views, so a
schematic and its assembly showing each other's views do not draw each
other again. The `drawing` query lists the view with `containing: true`.

```json
{"cmd": "set_policy", "component": "C0", "preset": "drawing"}
{"query": "linked_drawing_views", "base": "/designs/cart", "file": "/designs/cart/wiring.mitcad"}
{"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "cart.mitcad", "containing": true, "source_drawing": "D1", "source_view": 1}
```

Code: `core/model/src/policy.rs` (`Policy::drawing_only`,
`DRAWING_ONLY`), `core/model/src/document/drawing_only.rs`,
`core/model/src/document/components.rs` (`insert_file_reusing`),
`core/model/src/document/bom.rs`, `bom_structure.rs`,
`core/model/src/project_policy.rs`, `core/model-api/src/policy.rs`,
`drawing_linked.rs`, `drawing_tables.rs`. Tests:
`core/model-tests/links/src/drawing_only_5815_tests.rs` (the preset
saved and opened again, its refusals through the commands and a direct
call, undo and redo, a policy change that keeps a sketch, the schematic
linked twice with four ferrules in every view, on a drawing's parts list
and in the exported rows, a quantity read with Update Link, a placement
removed, a source gone and back, an empty Component design still refused)
and `core/model-tests/drawing/src/containing_views_5815_tests.rs` (two
assemblies offered by their paths, a view of one placed, refreshed after a
saved edit, gone and back, undo and redo, saved and opened again). The
application: app/COMMANDS.md, "Drawing Only designs".

## A sketch's brief definition

The `feature` query with `"brief": true` answers a sketch with a `def`
that tells what the sketch lies on and where, without what it draws:
`type`, `plane`, `plane_link`, `frame`, `origin` and `placement` as the
full definition has them, and no `entities`, `constraints`,
`dimensions`, `projections`, `texts`, `steps` or other lists. The rest
of the answer (`name`, `status`, `notices`, …) is the same. A base
feature is brief too ([A base feature's brief
definition](#a-base-features-brief-definition)); any other feature's
answer is the same with or without `brief`. A drawing of tens
of thousands of curves is then neither copied nor written out for a
reader that needs only its plane, such as the application's selection
card and timeline tooltip, which name what a sketch lies on.

```json
{"query": "feature", "uid": "F1", "brief": true}
```

Code: `core/sketch/src/def.rs` (`SketchDef::brief`),
`core/model-api/src/lib.rs` (`Query::Feature`). Tests:
`core/model-tests/sketch/src/sketch_brief_definition_5495_tests.rs`.


## A base feature's brief definition

The `feature` query with `"brief": true` answers a
[base feature](solid-features.md#base) with a `def` without the geometry
of its bodies: each body's `brep` has its `format`, `compression` and
`size` (of the uncompressed data, in bytes) and no `data`, and a body's
control `cage` is left out. Everything else is as in the full definition:
`source`, `operation` and the other fields, and each body's `name`,
`color`, `mesh`, `number`, `first_face`, materials and appearances. The
rest of the answer is the same. An imported body's stored geometry can be
many megabytes of text, which a reader that needs only names and sizes,
such as the application's selection card and timeline tooltip, then does
not get. A brief definition is for reading only: `add_feature` and
`edit_feature` refuse a `brep` without its data. Ask without `brief` for
the geometry, or to learn whether a body has a `cage`.

```json
{"query": "feature", "uid": "F1", "brief": true}
```

```json
{"type": "base", "source": "bracket.step",
 "bodies": [{"name": "Bracket", "color": [0.8, 0.8, 0.8],
             "brep": {"format": "occt", "compression": "zlib", "size": 6146}}]}
```

Code: `core/model/src/features/base.rs` (`BaseDef::brief`),
`core/model-api/src/lib.rs` (`Query::Feature`). Test:
`core/model-tests/files-exchange/src/exchange_tests.rs`.
## The material a preview removes

An `add_feature` or `edit_feature` command given to [`preview`](#preview)
with `"removed_material": true` also has the model work out what the
feature removes from each body it changes: the body before the feature
minus what the feature left of it. The report gets

```json
{"removed_material": [{"body": "F1.b0", "shown": ["F1.b0"], "amount": 320.0},
                      {"body": "F3.b0", "shown": ["F7.b1000000"], "amount": 320.0, "occurrence": "O2"}],
 "removed_material_unknown": ["F9.b0"]}
```

- One entry for each body that loses material; a body the tool passes
  through that the feature leaves alone (left out of a `cut_scope`, not
  among the `participants`) has none, and neither has a tool body a
  `combine` takes away.
- `shown`: the bodies whose occurrences lose it: what the feature leaves
  of the body, or the body itself when nothing is left. With `occurrence`
  (uids from the root) it was machined in that occurrence only, else every
  occurrence that shows one of them loses it.
- `amount`: its volume in mm³, of a surface body the area in mm².
- `preview_removed_shape(index)` returns the material of entry `index`, in
  the coordinates of the body's component.
- `removed_material_unknown` (when there are any): bodies the feature
  changed whose removed material the kernel could not work out, or whose
  amounts before, after and removed do not agree. The preview's `status`
  stays as it is.

Without the flag, or when the feature fails, the report has neither key. A
cancelled preview gives no report; a cancel while the material is worked out
gives up the kernel's call as one inside an evaluation does. The shapes are the preview's and go with
it; nothing of them is stored.

Code: `Document::preview_removed_material`
(`core/model/src/document/removed_material.rs`). An Extrude's or
Revolve's cut of its own component's bodies, or a Hole's (but not one with a
modelled or tapering thread or an undercut), removes what each body shares
with the feature's tool, so that is worked out first, but not for
a sheet metal body, whose walls may be cut square; else the kernel's
`removed_material` around the faces that differ, else a cut of the whole
bodies, each checked by the amounts before, after and removed. With
`MITCAD_LOG_TIMING` its time is a line on standard error with its parts
(`Timing removed material: 84.20 ms, Extrude2, 1 bodies: amounts 3.10 ms,
share of the tool 80.90 ms (gave 1 of 1), …`). Tests:
`core/model-tests/assembly/src/removed_material_6251_tests.rs`,
`cli.cut_preview_removed`; the view that draws it red:
[app/COMMANDS.md](../../../../app/COMMANDS.md#what-a-cuts-preview-marks-red).

## The name a feature takes by default

`add_feature` without a `name` gives the feature its default name: the word
of its type and a number (`Extrude3`), or by its type with `name_by_kind`
([Joints named after their
type](assemblies.md#joints-named-after-their-type)). Sheet
rules copied from a library are named after the library's rules
(`Shop 1.5`, or `Shop 1.5 (2)` when the design has that name;
[The Sheet Rules Library](sheet-metal.md#the-sheet-rules-library)). The
query `default_feature_name` says which name that is before the feature is
added; the application shows it in the name field of a command's panel.

```json
{"query": "default_feature_name", "def": {"type": "extrude"}}
→ {"name": "Extrude3"}
{"query": "default_feature_name", "def": {"type": "joint", "kind": "slider"},
 "uid": "F12", "follow_kind": true}
→ {"name": "Slider1", "after_edit": "Slider1"}
{"query": "default_feature_name", "def": {"type": "sheet_rules",
 "library_rules": {"library": "built_in", "id": "mitcad-aluminum-20"}}}
→ {"name": "Aluminum 2 mm"}
```

- `def`: the definition, or as much of it as is known: its `type`, a
  joint's `kind`, a motion link's `coupling` with its `type`, sheet rules'
  `library_rules` (`library`, `id` and the `project`, as `add_feature` takes
  them). A type the model does not know is refused, and so are library rules
  that are not there. With `library_rules` the query is of the file IO class,
  else of the model's.
- `uid`: an existing feature instead of a new one. `name` is then the name
  it takes when its own is taken away: its own when that is a default name
  already (`Extrude1` stays `Extrude1`), else the next one, itself not
  counted; for sheet rules that still come from a library, one after the
  library's rules. `after_edit` is the name it has after `edit_feature` with this
  `def` and no `name`: its own, or with `follow_kind` the one after its new
  type while its name is automatic.
- `name_by_kind`, `follow_kind`: as the command's. Either names a joint and
  a motion link by its type.

`edit_feature` with **`name`** renames the feature in the edit's undo step
(`Edit Base plate`), also when the definition stays as it was; a name given
wins over `follow_kind`. The rules are `rename_feature`'s ([Feature names
are not unique](#feature-names-are-not-unique)).

Code: `core/model/src/document/default_names.rs`,
`core/model-api/src/default_feature_name.rs`,
`Document::edit_feature_naming`. Tests: `panel_names_6699_tests`,
`library_rules_names_7174_tests` (`core/model-tests/api`).

## What deleting several features takes

`delete_plan` tells what deleting a selection of features with their
dependents takes, before anything changes. A feature of a linked component,
of a component inside a design linked with its components, or of the
assembly around a design edited in place cannot be deleted in this design,
and neither can a feature that one of those uses.

```json
{"query": "delete_plan", "uids": ["F5", "F7", "F8"]}
→ {"delete": [{"uid": "F7", "name": "First"}, {"uid": "F8", "name": "Second"}],
   "dependents": [{"uid": "F9", "name": "Extrude1"}],
   "keep": [{"uid": "F5", "name": "Outline",
             "blocked_by": {"uid": "F5", "name": "Outline"},
             "component": "C4", "component_name": "common",
             "reason": "linked", "link": "common.mitcad"}]}
```

- `uids`: the features, in any order; one that does not exist is refused.
- `delete`: those that can go, and `dependents`: the features not listed in
  `uids` that go with them, each once. What only a kept feature would take
  along is not among them.
- `keep`: those that stay. `blocked_by` is the feature that holds it: itself,
  or the first in the timeline of the features that would have to go with it.
  `component` is the component of `blocked_by`, and `reason` why its features
  cannot change here: `linked` (from the file `link`), `part_of_linked` (a
  component of the linked design `owner`, `owner_name`, from the file `link`)
  or `in_place` (the assembly around the design edited in place).
- `cam`: the nests, setups and operations that pick what goes, as the
  `dependents` query lists them; left out when there is none.

Every list is in timeline order. `delete_feature` follows the same rule for
the feature it is given and refuses one that is protected. For features
together with components, bodies and Build operations, `delete_set_plan` tells
the same and `delete_set` deletes them in one undo step; the application's
Delete uses those ([Deleting Build operations](build.md#deleting-build-operations)).

Code: `core/model/src/document/delete_plan.rs`,
`core/model-api/src/delete_plan.rs`. Test: `delete_plan_7409_tests`
(`core/model-tests/links`).

## The thread of a body scaled after it

A thread of a thread feature or a tapped hole goes with its body through a
`move`, an `align`, a transfer to another component and a `scale` after
it. Its size there is one for the `threads` query, `cam_holes`,
the callouts, the parts placed in the hole and the bolts of a simulation:

- **Its size** goes by the scale across its axis, all scales since the thread
  taken together. At most 5 % smaller or larger, the thread keeps the size it
  was given: a body scaled by 1.02 for a material that shrinks still has its
  M6. By any other scale it has the size a pattern's copy scaled so has: the
  size of its series at or below its major diameter times the scale (an M6
  at 1.5 times is an M9x1.25, at 1.25 times an M7x1), a custom thread its
  major diameter times the scale at its pitch.
- **Its length**, its offset and its `depth` go by the scale along its axis.
- **No thread** is listed on a face that a scale left not round, nor where
  the series has no size that small.
- `radius`, `start` and `end` are those of the body as it is. The geometry of
  a modelled thread is scaled with the body, its pitch too, and is not cut
  again at the new size.
- A joined body's threads have the scales of the body they were on before
  the join and those of the joined one after it. The `threads` query lists
  them on the joined body, callouts on it give them, and a screw whose shank
  was threaded before it was joined to its head is known by its thread; a
  body that a threaded one was only cut out of has none of them. The thread
  of a thread feature or a tapped hole is listed on the body that its own was
  joined to, or on each piece of a split one that has some of it: as long as
  what the join left of its face, a part of the face where it was, measured
  from the ends the face had before. So it is on the body that another was
  joined to, and on a copy of the face whose body, or the original's before
  it was copied, was joined. A straight cosmetic thread on a part of its
  face stays in place, too, where another feature, such as an `extrude`,
  closed or cut off the end of the face it is measured from: it loses what is
  gone of the face. The copy of a thread with an undercut there starts past
  the undercut, as the original does. A cosmetic tapering thread, over its whole face or a part of it, is
  as long as what a `combine`, an `extrude` or another feature left of its
  cone, at its place, and so is a copy of it, whatever became of the
  original's. Where the end it starts at is gone, `start_major_diameter` and
  `start_minor_diameter` are its diameters where it starts now, and
  `gauge_length` counts from there; it is 0, with the major diameter there as
  `gauge_major_diameter`, where the gauge plane is gone too. A copy has what
  its pattern scaled it by and, besides, what the bodies were scaled by; a
  pattern of features builds its copies again, so a scale before it does not
  count for them.
- A part placed with its options has no results to read: its threads go by
  its `scale` features of the same factor every way, and have no known size
  after an uneven one.

Code: `core/model/src/body_history.rs`,
`core/model/src/document/scaled_threads.rs`. Tests:
`threads_in_moved_bodies_7249_tests` (`core/model-tests/features-holes`),
`scaled_threaded_bores_7248_tests` (`core/model-tests/cam`),
`scaled_body_callouts_7249_tests` (`core/model-tests/features-patterns`),
`scaled_bodies_7249_tests` (`core/model-tests/joints`), and with the real
kernel `cli.cam_scaled_thread_holes` and `cli.simulation_bolts_thread`.
