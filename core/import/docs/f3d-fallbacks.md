# The .f3d import: fallbacks, outcomes and retries

Items that fall back to the file's stored bodies, the outcomes on the
timeline, items suppressed in the file, retries on the file's exact state
and the geometric tolerance rules around them. Part of the [.f3d
import](f3d.md) notes; the [import documents](../README.md#documents) list
the other topics.

Tests named below that no longer run (taken out on 27.12.2026, their reasons
in that change's commit): `cli.f3d_reported_cover_rounding`,
`cli.f3d_cleaned_stored_states`, `cli.f3d_frame_corner_roundings`.

## Fallback

- A modelling item suppressed in the file (its result number is -1 and
  the first or second of the three state bytes before its health
  reference is set) comes in as a suppressed feature with its
  definition, unchecked, or as a placeholder (*Items suppressed in the
  file*, mitcad#180). One whose third byte is set made its change in
  other components only (its parts there, mitcad#169) and is skipped at
  once, as an `.ipt` part's feature whose state the history does not
  hold is (mitcad#96).
- A modelling item whose operation the history holds but which changed no
  body, and which none of its definitions reproduces, failed in the file
  and is skipped too (*Matching rules*, mitcad#156); so is one that names
  an earlier item's operation, having none of its own (mitcad#343).
- An item with a known state that cannot be translated, fails, or does not
  give its state takes that state at once: one base feature (`base` with
  `replaces`; the changed bodies keep their ids, so later features
  continue on the stored bodies).
- Any other failing item waits. The next feature is tried on the bodies as
  they are and on each of the next history states put in by one base
  feature. The first combination that reaches a state settles it: the
  waiting items become `fallback` (they made that state, or added bodies
  to the state the next feature reaches) or `skipped` (the history shows
  no change by them). Items still waiting at the end take the last state.
- Without a history the first failure replaces every body with the stored
  design and later modelling items are skipped.
- **Final comparison:** the replay is compared with the stored bodies by
  volume; with `compare`, bodies whose measures differ by more than 1e-4
  also by surface deviation and boolean differences
  (`Kernel::compare_shapes`), each for at most ten seconds and all for at
  most a minute (`CompareOptions::seconds`: the deviations are sampled
  first, and the booleans, which on coincident or nearly coincident
  shapes can take minutes or not return, stop at the limit and are then
  missing). Bodies whose measures agree within 1e-4 (volumes within
  1e-6) are measured by a few points for two seconds at most and ten
  seconds in all, not counted among the 25 bodies (mitcad#4936,
  mitcad#4837), and never by booleans (an infinite
  `CompareOptions::booleans_above`, also where not every point was
  sampled; mitcad#4917). The seconds are on the import's clock
  (mitcad#874); the kernel keeps them on the wall clock, so it gets them
  at the clock's pace (`monitor::pace`), up to four times them, and a
  loaded run samples as much as an idle one (mitcad#4917). When every
  sample lies within 0.01 mm of the other body the
  booleans are left out (`CompareOptions::booleans_above`, mitcad#69), and
  boolean differences larger than the deviations allow (four times the
  volume they span over both surfaces: the booleans took nearly coincident
  bodies as apart, a relative difference of 2) are unknown, not a
  difference. Bodies that still differ beyond the matching tolerance are
  replaced by the stored ones (a warning names the base feature).

**States that do not rebuild.** A rolled-back ASM state whose conversion
loses faces or does not build is unknown (the report counts them): no base
feature takes it, and an item with that state is taken unchecked (its
first definition that builds). `mitcad-f3d-inspect history` names the
problem edges. Two ASM quirks are handled by the conversion:

- ASM puts the seam of a full cylinder on the line where it touches planar
  faces (a hole tangent to a wall), so the edge is used twice in each
  direction; it is taken as closed.
- B-spline edges whose ends are up to 0.004 mm off their vertices build
  with wider tolerances (gaps up to 0.01 mm accepted).

**Bodies the history already holds.** An item whose state lies behind the
replay (a base feature took the bodies past it; ASM states of reordered
items or other components can precede items the timeline puts earlier)
continues on those bodies: its first definition that leaves them unchanged
(a join of material they already hold) is taken, verified by them. Without
a history the same holds after the fallback to the stored design.

## The outcomes on the timeline

The report's outcomes stay with the features (mitcad#170, the model's
import notes, [reference/import-export.md](../../model-api/src/reference/import-export.md#the-imports-outcomes-on-the-timeline)),
made from the report itself at the end of the import, so that the
timeline and the report say the same:

- Each fallback records the base features it made (one per component that
  changed, `Importer::note_bases`) and the items they stand in for
  (`Importer::stands_in`: the item that settled it and the waiting items
  it took). Their note is `Stands in for <item> (<the item's note>)` for
  each item, the waiting items' `; in the fallback of <base>` left out.
  A fallback item whose base feature no call site recorded is found by
  its `features`. Base features whose uid a later undone try reused are
  left alone (only base features get these notes).
- A base feature made for another reason (the bodies brought to a state
  exactly, the stored bodies at the end) gets the report's warning about
  it (`Importer::base_warning`, which writes both).
- A `partial` item's features get `Partly imported: <its note>`.
- An item skipped as suppressed in the file (one whose definition did not
  come in, mitcad#180), as one the file keeps no result for, or as
  failed in the file gets a suppressed `placeholder` at its place in its
  component (`Importer::placeholder`), its note the item's note; items
  of no geometry (`Class::NoGeometry`) get none. The placeholder is not
  in the item's `features` (it builds nothing), so the report and the
  coverage counts are as before.
- An item suppressed in the file that came in as suppressed features
  (mitcad#180): its features get its note (`suppressed in the file; not
  checked against the file's history`); a suppressed sketch's says
  `suppressed in the file` after what it says otherwise.

The FreeCAD import does the same from its report
(`timeline_notes::freecad_notes`: fallbacks with their notes, partial
sketches and features) and adds a placeholder for a feature suppressed in
FreeCAD (`suppressed in FreeCAD; not replayed: ...`).

## Items suppressed in the file

mitcad#180 (`suppressed.rs`). **The state bytes.** The three bytes before
an item tail's health reference (`_f3d.flags`) are set only on items with
result number -1 (both corpora, 9043 items). With result -1:

| Bytes | Items in the corpora | What they mean |
|---|---|---|
| `000100` | 50 (extrusions, fillets, sketches, revolves, threads, a chamfer, a canvas) | suppressed itself (the user's action: the design API, the timeline menu, a configuration's row or a suppressed group's member give the same bytes) |
| `010000` | 64 (fillets, extrusions, sketches, revolves, threads, a chamfer) | suppressed through an item it depends on (a fillet of a suppressed hole's rim, the extrusion of a suppressed sketch) |
| `000001` | 5 (4 extrusions, a revolution) | the change is all in other components, in the item's parts there (mitcad#169); each has its part |
| `000000` | sketches, construction geometry, assembly items; modelling items at the end of the timeline | no result to keep, or after the timeline marker (never computed) |

Which of the two suppressed bytes an item has was settled with the
controlled variants: an item and its dependent are suppressed
together by suppressing the first, and then the dependent has `010000`
and the first `000100` (suppressing the dependent too afterwards leaves
`010000`); suppress the dependent alone and it has `000100`;
two independent items suppressed one by one both have `000100`. A
dependent's other bytes are the same as when it is suppressed itself
(the two models of a fillet differ in these two bytes alone). In the
corpora 24 of the 27 designs with suppressed items begin with a `000100`
item, as an item suppressed through another cannot come first; the other
three are versions of one design, whose first suppressed item is a fillet
with `010000` that follows a coil (its parent is not seen: unexplained).
Of the suppressed fillets, 32 of the 39 with `010000` have a face of an
edge that no history state holds (the parent's, or no edge between
the faces named), and none of the 9 with
`000100` has (the census). Items with these bytes also have
`01 01 00` where the others have `01 00 00` after the health reference
(the middle byte is 1 for either), and -1 where the others have the
number of their start state (the result number before theirs). An item
that failed in the file has the bytes and numbers of a healthy item; the
history tells it (mitcad#156, *Fallback*). `decode::item_state` reads the bytes,
`decode::item_suppression` tells the two apart (`Suppression::Direct`,
`Indirect`), the stream decoder writes `isSuppressed: true` for a
suppressed item, and `TimelineItem::file_state` and
`TimelineItem::suppression` give the import the state from either (an
external dump's `isSuppressed` has no bytes and counts as direct).

**After the timeline marker**. Two more state bytes stand in
front of an item's last reference (`_f3d.after`: the two bytes before the
`6CCF41D5` reference that follows the health reference's `5FBE538E`
one). They are `00 00` on every ordinary item; the first is 1 on a
suppressed item (the middle one of `01 01 00` above) and on most items
after the timeline marker; the second is 1 on every item after the
marker (rolled back in the file). The controlled variant of a rolled-back
hole and fillet has `00 01` on both (the items keep their result
numbers, which the history no longer holds). In the corpora 52 items have
the second byte (10 of them with a result number), among them every one
of the 26 modelling items that have result -1 and no state byte (the 13
removal items, which have no result of their own, are no such items),
and they are the end of the timeline in 15 of the 16 designs that have
any (the sixteenth lists a component inserted from another design after
the root's last item). The decoder writes `isRolledBack: true` on such
items and the timeline's `original_marker_position` and
`restored_marker_position` (the position of the first of them).

**Suppressed features.** A modelling item suppressed in the file is
translated as any other (its inputs are decoded as on other items), its
definitions tried in their order (those a proven rule decoded first), no
guesses: no history state checks them, as the file keeps no result for
the item. The first that builds is taken: `parametric`, not verified,
note `suppressed in the file; not checked against the file's history`;
then it is suppressed. Items suppressed in a row (an extrusion and the
fillets of its edges, a sketch and its extrusion) stay built until the
next item that is not suppressed, so that each is translated on the
bodies the ones before it make, as in the file; then the run is
suppressed (all at once since mitcad#4532), and the bodies are those before it (a
warning says so if not). An item whose definitions do not build on the
run's bodies is tried on the bodies without them (it may have been made
while they were suppressed); when it builds there, the run before it is
suppressed and a new one starts with it. Suppressed sketches and
construction geometry come in as usual and are suppressed with their run.

**Runs closed before the item** (mitcad#4177). An item that is not
suppressed closes a run, also a sketch or an extrusion between suppressed
items that the file made while they were built. A reported design
suppresses two revolutions, then (after the sketch of a cut, which is not
suppressed) a cut into the material they add and a fillet, then (after an
extrusion that is not suppressed) six fillets, four of them of the cut's
edges: the cut cut into no body on the bodies without the revolutions,
and the fillets' edges were on no body. So an item suppressed through an
item it depends on (`010000`), or one whose definitions built nothing on
the bodies (a cut that cuts into no body, a join that touches none), is
tried again, when its definitions do not build on the bodies as they are,
with the features of the runs closed before it unsuppressed in timeline
order; they and every feature that built before must build. When a
definition of the item builds there, those features join its run and are
suppressed with it; else they are suppressed again as they were.
That rebuild stops at the first of those features, or of the features
that built before, that fails, and when the item's time is over
(mitcad#4795, `RecomputeMonitor::stop_at_failure_of`): the unsuppress is
refused, nothing changes, and the item is not tried there. A reported
box's suppressed join was retried with a fillet suppressed 120 items
before it built again, and the rebuild went through every feature after
the fillet (a dozen modelled threads, a long rounding) for 114 to 190 s
before it found that they did not all build. The placeholder's note then
ends `with the items suppressed in the file before it built again, a
feature that builds without them fails, so it was not tried there` (or
that the item's time was over); where they built and its definitions did
not, the note gives the first reason as before. Only the features of
those runs that can change what the item reads are built again: those in
its component or in the component of a feature its definitions name, and
those that cut across components (all of them where no definition of the
item was translated or one could not be read). Where there are none, the
retry is not tried. That box's fillet was in the box, and the join in the
lid: its retry built the fillet again for nothing, and neither stop
ended it in time. A chamfer after the fillet built another way (past
the narrow faces) and so did not fail, and a later chamfer's evaluation
alone ran for over a minute. The item's time runs on the import's paced
clock, which a loaded check slows to a third of the wall clock, so the
test's wall-clock limit came first. Where no definition of the item was
translated because its edges found by their names did not build (the
replay lacks an edge an item suppressed before it would make,
`missing_in_replay`), the components of those edges' bodies stand for
what it reads (mitcad#4929): the decoder looks for them in the history of
the item's component, or of the one an input names. The same box's
suppressed lid fillet, whose edges a suppressed join before it would
make, was retried with the box's features from its fillet on built
again, and one chamfer of the box went through over a hundred tries in
one evaluation until the check's limit. Each feature that built is now
given ten times the time its evaluation took then, at least 5 s
(`RecomputeMonitor::limit_evaluations`); one that runs longer is cut
short inside its evaluation, the retry gives up, and the note ends `with
the items suppressed in the file before it built again, a feature that
builds without them took far longer than it did then, so it was not
tried there`. The
decoder looks for a suppressed item's inputs in the state after the last
item before it that the file keeps a result for, which lacks what the
items suppressed before it would make: an edge input a face of which is
not in that state is noted as in no state (`_f3d.found`
`suppressed in the file: a face of the edge is in no state of its
component's history (an item suppressed before it would make it)`), and
the import finds it on its replay by the curve the input stores
(mitcad#3987) or by its names (mitcad#4003), as other edges in no state.
Where an item of its component suppressed before it, since the last one
with a state, may change bodies, an edge whose two faces are in that
state but meet in no edge there is noted so too (mitcad#4363): a
suppressed fillet of the edges between a suppressed cut's floor, named
after the face the cut was sunk into, and the sides of an earlier cut,
which meet only once the suppressed cut is made.
A closed edge (where a hole meets a revolved face) whose stored curve is
no circle, which the replay splits into pieces at the seams of its
faces, is found by that curve itself (mitcad#4207): the edges of one
body whose ends and middles lie on it, that join into one closed loop
and whose lengths add up to its. A body input of such an item names its
body by the record of the state before the suppressed items, which no
longer holds the body as they changed it; while their features are
built, the body an earlier input found by the same record in the same
state is that body (mitcad#4207).
A face input whose face no state holds at all has no point for the
import to find it by (mitcad#4532: a reported plate's thread, suppressed
through the cut that made its three tapped holes, names the cut's side
faces, and the cut is suppressed in the file, so no state has them). The
face's first name is then one tag of one operation (`4[314]`): the
item whose operation it is, the profile curve its side face names list
for that tag, and the replay's face that item's feature swept from that
curve (its largest piece) is the face, which exists while the closed
runs are built (`face_by_side_name`, `core/import-replay/src/side_faces.rs`).
Where the name leads to no face either, the placeholder's note says so
("no state stored in the file holds it, and no face built here is the
one its name gives"). The features of the closed runs are unsuppressed
all at once, and a run's features suppressed all at once, in one
recompute (`Document::set_suppressed_many`): one at a time, each change
rebuilt every feature after it again (that design spent 112 s of its
220 s import on the four features of its closed runs).
A suppressed extrusion whose profile is faces of bodies alone, no profile of
a sketch, is looked for the same way (W-167): a face without a point is the
side face its first name gives, where the replay has that face in one piece
(`whole_face_by_side_name`), and the item then counts as read as with a face
found in a state. Where a face is not found the item stays out, its note
`a face its profile selects was not found: no state stored in the file holds
it, and no face built here is the one its name gives`. It does not take the
regions of the last sketch before it, which an item with a state may try, as
the state checks them: a reported box's lid has two suppressed extrusions of
two different faces, and both had come in on one region of one sketch. The
same holds for an item after the timeline marker. A later suppressed join to
what such an item would add then stays out too, as it touches no body without
it (W-194: that lid has one, which had come in on that region). Besides a
side face swept from a sketch's curve, a name leads to two kinds of faces
(W-301, `Importer::named_face`; that lid's three extrusions come in so):

- The face where an extrusion starts (tag 1) or ends (tag 2), or a
  revolution by one angle. By a distance to each of two sides and with a
  symmetric distance tag 1 is where side two ends and tag 2 where side one
  does (W-716), in MitCad's names `end` and `start`. Read so from the states
  of the designs at hand, also from a start offset from the profile's plane
  for one side by a distance and for a symmetric one (`end_role` has the
  counts). Up to the next face, with two sides of which one is through all,
  up to an object or not of a positive length, with a thin wall to two sides
  and with a start on a selected face the name leads to no face: no design
  has shown which end is which there, and a thin wall's names are on the
  profile's plane too.
- A side of an extrusion of a body's face: the edge of that face it was
  swept from is given by the names of the two faces along it, which are
  looked for in the same way. Where two sides were swept from pieces of one
  such edge, the sides next to them have to be those the file gives, else
  the name leads to no face.

The retry with the closed runs builds only those in the item's component and in
the components of those faces' bodies, as for a dressup's edges
(mitcad#4929).
A feature of the open run (the run the item is in, built on the bodies
without the closed runs), suppressed in the file itself, that fails in
that rebuild does not end it where no definition translated for the item
names it (mitcad#5883): it is left suppressed for the retry, the
rebuild goes again without it, and every feature that is built there
must still build. It is no part of the design the item was made on as
the file stores it. A reported design's suppressed fillet of a plate's
edges at a tube node came in on the bodies without the suppressed
revolutions and the rounding of that node, whose valleys take those
edges away; once that rounding came in with its definition, the
fillet's failure ended the retries of the later suppressed items of its
run, a fillet of a hole's edge on a revolution's face among them. An
item that reads such a feature finds no input of it there, and its own
reason is given.

The curves a suppressed item's inputs store are the ones it had when it
was last computed. Where the design was edited before it afterwards,
they are stale, and the edges they name may no longer exist at all: a
reported design's suppressed fillets round edges of tubes whose
diameters were enlarged (from 34 to 39 mm) and of a plate moved along
the corner's axis after they were suppressed, so that the revolved face
they meet now meets no tube's outer face. Such fillets stay placeholders:
the edges their names give are not in the design as it is now.

Unsuppressing a feature in MitCad builds it where it stands (the items
before it in its run unsuppressed too, where it uses them, as in the
original application).

**Placeholders.** Where no definition builds (no translation, no inputs
decoded, only guesses, every definition fails, or the import gave up on
the item: stopped, out of time or memory, after the fallback to the
stored bodies), the item is `skipped` with `suppressed in the file; its
definition did not come in: <why>` and gets the placeholder of mitcad#170.
Suppressed assembly items get a placeholder, suppressed items of no
geometry none.

The report counts the suppressed modelling items
(`suppressed.suppressed_as_features`, `suppressed_as_placeholders`; the
text: `suppressed in the file: n modelling items as suppressed features,
m as placeholders`, with `(k of them through another suppressed item)`
for those suppressed through another, `suppressed_indirectly`, whose
placeholders' notes end `(suppressed through an item it depends on)`);
the corpus test prints their totals.

**Rolled-back items**. Where the timeline ends with items
after the file's marker (*After the timeline marker* above; not when
an item that is not rolled back comes after them), a modelling item after
it is taken as a suppressed one is: its definitions in their order, no
guesses, the first that builds, `parametric`, not verified, note `rolled
back in the file (after its timeline marker); not checked against the
file's history`, else a `skipped` placeholder `rolled back in the file
(after its timeline marker); its definition did not come in: <why>`. The
items stay built on each other while the import runs; at its end the
marker is moved before the first of them (`close_rolled_back`), so they
come in rolled back (status `rolled_back`) and the final bodies, which
the import then compares with the file's, are those before them.
Sketches and construction geometry after the marker come in as usual,
after it. The inputs are looked for in the state after the last item
before the item, as a suppressed item's (`inputs::no_result_state`).
The report counts them (`suppressed.rolled_back_as_features`,
`rolled_back_as_placeholders`; the text `rolled back in the file: n
modelling items as features after the marker, m as placeholders`). Before
this the items were tried against states the file does not keep and ended
as placeholders or fallbacks; MitCad moves the marker with its timeline
commands, so unrolling them builds them where they stand.

**Inputs.** The decoder finds a suppressed item's named inputs (fillet
and chamfer edges, faces, bodies) as any item's, in the state just
before it; the file keeps no state of its own for it, so that is the
state after the last item of its component before it
(`inputs::starts`, `Timeline::state_at`), and the notes say `before item
n (suppressed in the file)`. A fillet's edges between faces that a
suppressed item before it made (a fillet of a suppressed extrusion) are
in no state the file keeps: such a fillet stays a placeholder (`a face
of the edge is not in the history state`). A placeholder of a fillet or
chamfer gives why its edges found by their names did not build; the
history's guesses of its edges are not worked out (none could be taken).

Limits: a suppressed item after a pending fallback is translated on the
bodies before the pending items, and a later base feature that replaces
those bodies overrides what it builds when unsuppressed (an edit before
such a base feature makes it warn that changes before it do not show,
mitcad#5379, [reference/import-export.md](../../model-api/src/reference/import-export.md#the-imports-outcomes-on-the-timeline)); a feature
suppressed in the file is not checked, so a definition that builds but
differs from the file's (another direction, other regions) is not seen.

## Large designs, fifth round (mitcad#119)

A profile of a 256-item design with stored bodies of 14 662 and 23 430
faces and what it changed are in [docs/performance.md](../../../docs/performance.md):
the checker's two quadratic steps on those bodies (port patches 0120 and
0121), face lookups through a point that pass over faces by their boxes
(`Kernel::face_boxes`), the edges of bodies kept within a budget of edges,
sketch snaps that project only the edges near each linked curve, face
counts from the shape's own map, and a quicker hash of entity indices and
circle seams worked out in parallel while reading. The design imports in
82 s instead of 149 s with eight threads and 169 s instead of 301 s with
one, with the same reports.

## Fallbacks without a B-rep round trip (mitcad#244)

A fallback's base feature holds the stored bodies as B-rep data. It used
to write each body's data and read it back to evaluate the feature, which
also named every face again and measured and checked the read body anew:
on the large design above about 2 s per fallback on its two large bodies.
Now the base feature's first evaluation adopts the shape the data was
written from (`Kernel::adopt_shape`; `Document::add_base_features` hands
the shapes to the evaluation beside their data): the same faces in the
same order with the names the data would get, sharing the stored body's
B-rep instead of a copy, and keeping what was measured of it that does
not depend on names (volume, box, face measures and boxes, edge curves,
the checker's verdict). The data is still written, for the design file;
an evaluation later (a design opened from its file) reads it. On that
design the reports are byte for byte the same; the import took 156 s
instead of 170 s with one thread and 76 s instead of 86 s with eight, and
its peak memory went from 2.5 to 1.9 GB and from 3.5 to 2.9 GB.

A retry of an item on the exact state before it replaced every body of
the replay, also those it already had; it keeps them now (next section).

## Retries on the file's exact state (mitcad#283)

An item whose definitions give no state on the replay's bodies is tried
again on the history's state before it exactly (in half its time), when
the bodies before it carry an earlier item's approximation (they are the
state's only within the matching tolerance), or when it is a fillet or
chamfer the geometry kernel failed on them (the stored state's edges are
split otherwise, and a rounding that fails on one builds on the other),
or any other item one of whose definitions the kernel failed on them
(`kernel_failure`: an invalid result, a failed boolean or taper, an
offset of faces left open, a delete of faces whose neighbours do not
close the gap, mitcad#325 and mitcad#2557);
also an item the history names no state for, on bodies that carry an
approximation (`retry.rs`).

The replay's bodies that are already the state's were imported
correctly, and they stay: those that measure as a body of the state
(`Sig::same`), and those near one (`Sig::matches`) whose faces lie on its
faces within the geometric tolerance (`geometric_tolerance`, 0.01 mm:
the faces each has and the other lacks, `Kernel::new_faces`, measured
against the other's faces, `geometric::body_distance`). Only the bodies
that differ from the state (and the state's bodies the replay lacks, and
its sheets) are brought to it by a base feature, and the item is tried
there. Where nothing differs there is no retry: an item that still fails
takes the file's bodies as any item that fails (*Fallback*), and the
bodies before it stay parametric. Before mitcad#283 the retry replaced the
bodies the replay had within the tolerance (and, for a fillet or chamfer
the kernel failed on bodies that were the state's exactly, every body).

Replacing those bodies too is the user's choice (`import_f3d`'s
`retry_bodies`, `mitcad-cli import-f3d --retry-bodies keep|replace`;
`Options::retry_bodies`): `keep` (the default, also of the corpus tests),
`replace` (as before), or, in the application, `ask`: the first time a
retry would replace a body that matches, after the retry keeping them
gave no state, the import asks through the document's job
(`RecomputeMonitor::ask`, `RetryChoice`), and the answer holds for the
rest of the import, its later tries (after a hang) and the documents it
refers to. While the question waits the import ticks its watchdog.

The report's item gets `exact_retry`: the state, `keep` or `replace`,
the replay's bodies `kept` and `replaced` (`<name> (<uid>)`), and whether
the item `matched` there (else the replacement was undone, or none was
made); the text report a line under the item. The design's
`retry_question` names the item asked at and the answer.

Checked on a design of 256 items (content id `0b758b01`): its six
retries gave no state before either (all fell back), so the outcomes are
the same (220 parametric of 256, 31 of 31 final bodies exact); the retries
now keep the bodies within 0.01 mm (0.2–2 µm here) and replace only those
off by more (0.17 mm, 2.1 mm). On five smaller designs whose fillet
gave its state only on the stored bodies (content ids `59a1e52b`,
`7aa27c24`, `3a5fe9db`, `e4424061`, `4fe294cf`), the fillet now takes the
file's bodies by default, the bodies before it staying parametric: those
bodies are the file's within 0–3.4 µm, but an earlier item split their
faces otherwise (a revolution's or extrusion's face in two, a chamfer's
faces; one more face than the stored body, nine more on one), or the
fillet runs over an earlier fillet's own surfaces (one design), and the
geometry kernel fails the fillet on the replay's edges. What these need is
the fillet building on the replay's split faces (or the replay's faces
merged where the file has one), not the stored bodies.

## Fallbacks keep the bodies imported correctly (mitcad#285)

Every other base feature that brings the replay's bodies to a history
state or to the stored design keeps the bodies that match it as the
retry above does (`Stay::Matching`, `Importer::pair_within`): an item's
fallback, the pending items' bodies (one at a time or in one step with an
item), the state after an approximate extrusion or a guessed pattern or
mirror, the state at an item that failed in the file, and the stored
bodies at the end. A body that is the state's body exactly, or whose
faces lie on it within the geometric tolerance, was imported correctly and
stays as the replay made it, parametric; only the bodies that differ by
more (the bodies of the items that failed among them) are replaced.
Before, each of these replaced every body that was not the state's
exactly. The bodies kept carry their difference on: the distance the
replay carries from the state is measured after such a fallback.

What found bodies of the next states by their measures exactly now
treats a body kept within the tolerance as its stored body
(`Importer::stored_counterparts`), which a later state that leaves it
alone holds exactly: the combines, splits, removals and fillet edges
guessed from the bodies the next states change (a combine took a kept
body for its target before). Moving bodies into a new component takes
the same body, else the nearest within the matching tolerance.

Checked on 27 designs whose items take these paths (content ids, items
parametric before → after): `0b758b01` 220 → 220 of 256 (final bodies
31 of 31 within the tolerance, 29 of them exactly; the two others are
the replay's own, kept), `b596234a` 53 → 55 of 66 (the component move
and an extrusion after it now find the replay's bodies), `a1c980ab`
22 → 22 of 26 (a combine that fell back is now parametric, an extrusion
falls back, below), `f9d6d78a` 68 → 67 of 78, `9e53857a` 24 → 23 of 28,
`ad0df696` 13 → 12 of 14, and the other 21 the same; 1278 → 1277 of
1502 items in all, with 29 base features that bring bodies instead of 44.
What now falls back:

- An extrusion that joins a small cylinder to a body a chamfer made 2.6 µm
  off the file's (the chamfer's body has one face more than the stored
  one, 1.5 · 10⁻⁵ of its volume): on the replay's body the tool stays
  apart from it (it comes in as a solid of its own); the join's near-contact
  fusing reaches 1 · 10⁻⁵ mm only. Needs the join to fuse within the
  import's geometric tolerance where the tool touches nothing, or the
  chamfer's face as the file splits it.
- A join of an extrusion on a body whose faces each lie on the file's (no
  face off; its volume 1.8 · 10⁻⁵ off, the stored faces' measure): the
  geometry kernel's boolean gives an invalid face (intersecting wires) on
  the replay's body and a valid result on the stored one. Needs the join
  retried with a fuzzy value when its result is invalid.
- A base feature of the file whose state is the one before it: it was
  counted parametric because its fallback replaced a body of the replay
  that was 1.4 µm off (one face more than the stored body); nothing
  replaces that body now, and the item is skipped as one that changes
  nothing in the history.

## Joins within the geometric tolerance (mitcad#298)

A body kept within the geometric tolerance (above) can make a join that
works on the stored body fail on the replay's. The import therefore gives
the document its geometric tolerance as the join tolerance
(`Document::set_join_tolerance`, kept in the design file; reference/solid-features.md
*Join tolerance of imported designs*), and the joins of its features go
through `Kernel::join_within`: where the exact join fails, a tool that
touches no target joins the targets within the tolerance, a tool solid
left on its own beside a target within it is merged, and an invalid
result is tried again, each with the smallest fuzzy value that works
(from 1e-5 mm up). Joins that work exactly are as before. Checked on the
designs of the section above (content ids, items parametric before →
after):

- `a1c980ab` 22 → 23 of 26: an extrusion joining a small cylinder to a
  body that a chamfer made a few micrometres off the file's (the chamfer
  is built 0.1 % smaller than asked: at its exact size it takes a face
  away, which the geometry kernel cannot build, so the body keeps one face
  more). The cylinder's start face lies within 1e-6 mm of the body's face,
  so it touches, but not on it for the exact boolean, which left the
  cylinder a solid of its own; it now merges with a fuzzy value of
  1e-5 mm. The joined body is the replay's own (4.4 · 10⁻⁵ of its volume
  off the file's, the chamfer's difference), where a base feature brought
  the stored body before. One linked curve of a later sketch no longer
  lies within the snap distance (2 µm) of the replay's edge, which
  carries the chamfer's difference, and is kept as fixed reference
  geometry (one projection fewer).
- `9e53857a` 23 → 24 of 28 and `ad0df696` 12 → 13 of 14: a join of a
  plate whose face lies on a face of the body, against the line where
  two pipes of the same radius meet (the body's faces all lie on the
  file's; its volume 1.8 · 10⁻⁵ off). The exact join's result had an
  invalid face (intersecting wires); with a fuzzy value of 1e-5 mm it is
  valid and matches the file's history. A later cut in the first design
  still falls back as before: its result on the replay's body is invalid
  (an unorientable face), a cut, which keeps its exact behaviour.
- `0b758b01` 220 → 220 of 256, the final bodies as before.

## Faces the replay split where the files have one (mitcad#284)

The extra faces of those five designs had three causes. A revolution or
extrusion joined onto a cylinder of the same radius left two faces of one
cylinder where their seams lay half a turn apart: the face merge after the
boolean failed to rebuild the merged face's seam (OCCT port patch 0220);
the faces now merge, as in the files. A chamfer as wide as a ring beside
its edge gave the edges along the ring's far circle p-curves half a turn
off (a tolerance of the ring's diameter) and a rounding of them failed;
and a rounding as high as a boss's wall left a sliver of the wall (built
0.1 % smaller): both are fixed by the port's patches 0144 to 0149
(mitcad#263). Checked by content id (features parametric, all verified
against the file's history; final bodies within 1e-5 of the file's):

| design | before | after | what still falls back, and why |
|---|---|---|---|
| `59a1e52b` | 12 / 13 | 13 / 13 | |
| `4fe294cf` | 23 / 24 | 24 / 24 | |
| `3a5fe9db` | 24 / 25 | 23 / 25 | the boss's foot is now rounded exactly (its wall vanishes, as in the file); rounding its top edge then, between the top and the foot's torus, fails in OCCT's walk for any radius (a boss with an exact foot rounding reproduces it); a chamfer as wide as a face is still built 0.1 % smaller, and a later rounding fails at a vertex beside its sliver |
| `7aa27c24` | 12 / 13 | 12 / 13 | the chamfer of a pocket's floor edges takes away both faces of its edges (the wall and a ledge, both 1.5 wide): OCCT builds it only 0.1 % smaller, and the rounding after it fails on the slivers |
| `e4424061` | 7 / 8 | 7 / 8 | the replay is the file's within 0.5 µm (the file's edges there carry that as their tolerance); the rounding of a square hole's vertical edges fails in OCCT's walk at their upper ends on an earlier rounding's corner torus, and builds on the stored body |

## Roundings and chamfers left from mitcad#284 (mitcad#300)

Three causes, each in OCCT's fillet (port patches 0350 to 0352):

- A rounding whose contact runs along the far edge of a face it consumes
  (a boss's foot rounded as high as the boss) marked the edge it leaves
  between the blend and the face beyond (the boss's top, at a right angle)
  as tangent, and so did a rounding with the walls of a hole cut through it
  before. Rounding such an edge later failed in the walk for any radius:
  the boss's top edge, one closed edge, was taken for a contour ending at
  its vertex; at a hole's corner the walk went on past the corner's top onto
  the earlier rounding's torus as if it continued the hole's wall. The
  stored bodies carry no such mark (they split the boss's top circle in two
  arcs, which is why the rounding built there). Patch 0350.
- A chamfer of a pocket's wall foot, a closed chain of lines and arcs, as
  wide as the ledge under it and as high as the wall (both faces of its
  edges vanish): along the lines the contact on the ledge's boundary was
  lost, and the stripe's start was a point where its ends had been made
  vertices. Patch 0351. Where the edge is convex (a lip over a wider
  pocket, as here: the chamfer folds back under the top), the top was given
  the wrong side of its edge with the chamfer, an invalid shape. Patch 0352.

Checked by content id (features parametric, verified against the file's
history):

| design | before | after | what still falls back, and why |
|---|---|---|---|
| `3a5fe9db` | 23 / 25 | 24 / 25 | the boss's top rounding (Fillet4) is now parametric. Two chamfers as wide as a tab and a strip of the plate's top (Chamfer1, Chamfer2) are not built at their exact size: the strip's far side is three edges end to end, and the strip goes on past the chamfered chain's ends as a face of the same plane; Chamfer1 is built 0.1 % smaller (2 µm short at the strip's corner). On the stored body before it, Chamfer2 now builds exactly (0352; before, an invalid shape); on the replay's body, 2 µm off at that corner, its exact try gives an invalid shape that healing repairs to a wrong volume, and it falls back (before, it was built 0.1 % smaller and the rounding after it, Fillet10, failed on its sliver; now Fillet10 is parametric on the file's body). What is needed: Chamfer1 built at its exact size (a contact along a chain of edges of the consumed strip, the strip's coplanar continuation at the chain's ends) |
| `7aa27c24` | 12 / 13 | 13 / 13 | |
| `e4424061` | 7 / 8 | 8 / 8 | |

The 249 fillets and chamfers of the mitcad#107 failure dump give the same
outcome with the patches as without, through MitCad's dressup and through
OCCT's fillet alone (161 built by the dressup, 166 by OCCT, 113 of those
valid).

## Measuring points against free-form faces (mitcad#442)

The geometric check's first measurement of `db73863f` item 27 (a
rounding of both crest edges of a thread cut as a groove: 49 new faces,
16 points each, against the file's body, whose thread flanks are splines
of 2484 mm² over the whole thread) took 19–40 s of the item's 60 s, so
the item fell back when the closer definitions it looked for after it
ended past its time. Sampled under a debugger, every stack in
`analysis_boundary_distances` was in OCCT's distance query from a point
to one face (`BRepExtrema_DistShapeShape`), called by the boundary
index's `nearest` for each point not placed on a face by its projection
(a point of the replay's rounding lies within 1e-4 mm of the file's
spline approximation, not within the 1e-5 that places it): building the
query's search grid over the whole flank (a third of the samples) and
classifying each extremum it found, one a turn of the thread, with a
classifier set up anew (the rest). The large-spline path that lets go of
a projection after each call was not the cause: nothing it lets go of is
rebuilt per point.

A free-form face is now measured from what the boundary index keeps of
it (`BoundaryIndex::free_form_distance`, `core/cpp/bridge/analysis.cpp`):
the distance to its edges, then a local search of the surface
(`Extrema_GenLocateExtPS`) from each of its grid's points nearer than
their neighbours and nearer to the point than the edges plus the grid's
reach (any extremum nearer than the edges has a grid point within the
reach), the nearest first, each foot point taken where the face's kept
exact classifier puts it on the face. Cones, tori and a point with more
than 64 such grid points (about as far from much of the face) keep OCCT's
query. Over the design's import, measured beside OCCT's query point by
point (about 20 000 points), 80 distances differed by more than 1e-7 mm,
each one nearer than the query's, with its foot point on the face by
OCCT's own classifier: the query had missed or misplaced an extremum (by
2e-3 mm at most for distances under 5 mm). The import's report is the
same.

| `db73863f` item 27, debug build | before | after |
|---|---|---|
| first measurement of its 49 new faces | 18.8 s | 2.5 s, 2.5 s |
| its geometric check | 19.2 s (20.9 s sampled) | 2.9 s, 2.8 s |
| the item | 29.8 s, parametric | 10.1 s, 10.7 s, parametric |

`core.bridge` (`test_boundary_distances_off_free_form_faces`) measures
points off a wavy spline of many knot spans and off its prism's extruded
sides, in two calls: every distance OCCT's query's within 1e-6, and the
query itself not run (`analysis_whole_face_searches`).

## Import into a document with existing bodies

History replay records the receiving document's body UIDs and shape versions
before importing (`src/body_scope.rs`, mitcad#624). Those solids and sheets
are outside this import: references, candidate signatures, geometric shape
checks, fallback replacement and the final report see only replayed bodies.
Identical geometry cannot make an existing body stand for an imported one.
The same scope follows candidate workers' document copies. Its guard is tied
to the actual document and restores the preceding scope when dropped, so
nested imports and separate documents with the same UIDs remain independent.

Implicit boolean participants are restricted to imported solids. An initial
join without an imported target creates a new body, and a candidate that
would change or remove a receiving body is undone and rejected. The `.ipt`
wrapper also limits its measured imported-body report to new UIDs. The mock
tests cover matching and different existing solids, existing sheets, verified
and fallback replay, worker copies and undo/redo; `core.exchange` checks the
same case with the synthetic hidden steel cube and an existing aluminum cube.


## Final bodies that differ from the stored ones (mitcad#1175)

The replay matches a state within 1e-3 relative (`history::RELATIVE`),
so a final body that close to the stored one came in without a word. The
final comparison (`compare_final`) now adds one warning,
`DesignReport::body_differences`, that names (the first five of) the
final bodies that are not those stored in the file: a stored body the
replay has none for, a body whose volume differs by more than 0.01 %
(`BODY_VOLUME_TOLERANCE`, 1e-4 relative since mitcad#1893: within it the
import report shows the body as matching the file's, the difference in
its note; 1e-6 before) or whose faces differ in number (the
report's `bodies[].file_faces` and `mitcad_faces`; fewer by no more than
the file's splits and slivers, `file_split_faces`, are the file's faces,
mitcad#4832 and [the final bodies](f3d-final-bodies.md)), and a replayed body
the file does not store. Like every warning it is among the import's
notices, which the application shows after the import. Where a fallback
brought the stored bodies, they agree and nothing is said.

## Form bodies and their control cages (mitcad#1365)

The import has no translation of a Form item: its bodies come in as the
file's stored bodies, through a fallback base feature, like any item it
cannot rebuild. The cage those bodies were made from is a
`TSplines.BlobParts/*.tsm` entry of the document (a line-oriented
`TS0200` program). The stream decoder reads every such entry into
`_f3d.cages` (SCHEMA.md; `core/f3d-design/src/cage.rs`): the control
vertices with their own grips, the faces as vertex rings, the edges with
their knot intervals, creases and boundary, the vertices' subdivision tags
(smooth, dart, crease, corner by their creased edges) and the secondary
grips; the symmetry blocks, editor selections, grip layouts and the
edge-knot mirror are kept as written. A cage is joined to the design by
its entry's name: the object that holds `TSpline.<uuid>.tsm` (the cage's
serializer) refers to the cage's surface record right after the name, and
the timeline item that the records referring to either refer to is the
Form item.

MitCad has no T-spline surfaces, so the cage is kept as data with the body (`BaseBody::cage`,
`core/model/src/features/cage.rs`, in mm): it is saved and read with the
design and does not take part in the body's evaluation. When a fallback
brings in new bodies (`core/import-replay/src/cages.rs`), each cage that
no body of the design keeps yet, and whose item is not after the items
replayed so far, goes to the new body it encloses most closely: a surface
lies in the convex hull of its control points, so a Form body's box lies
inside its cage's grip box (with a margin of 2 % of the box's diagonal
plus 0.1 mm for the kernel's loose boxes of curved faces); the body whose
box comes closest to the cage's takes it, each body and each cage once. A
cage that encloses no new body stays in the dump only.

None of the private corpora's files holds a cage entry (6.11.2026), so the
decoding and the join are checked on synthetic programs and records only
(`core/f3d-design/src/cage.rs`, `core/import-replay/src/cages.rs`,
`core/model/src/features/cage.rs` tests).

### A kept cage opened as a Form (mitcad#1757)

A kept cage that is uniform (degree 3, every control point its vertex's
own with a weight of 1, every edge of the same knot interval) maps onto
the cage of MitCad's Form feature (`ControlCage::form_cage`): the vertices
and faces in order (ids 1, 2, …), the faces turned to run counter-clockwise
seen from outside (`mitcad_subdiv::orient`), the creased edges between two
faces creases and the corner vertices corners. `form.create` with the
primitive `kept_cage` opens it as an editable Form (`core/model-api/src/reference/sweeps-surfaces.md`,
*Forms from imported cages*). The import does not do this by itself: the
Form's surface is the Catmull-Clark limit surface of the cage, which is
the stored faces on the cage's regular quads but not exactly near star
points and T-junctions, and the import keeps the bodies the file stores.
The report's `form_cages` (and its text, `control cage of <body>: …`) says
of each kept cage whether it opens as a Form and, if not, why in words: a
cage with secondary control points, rational points or knot intervals of
their own stays the file's body only. Tests on synthetic decoded cages
(`core/import-replay/src/cages.rs`, `core/model/src/features/cage.rs`,
`core/model-commands/src/document/kept_cages.rs`).

## Differences carried on from earlier items (mitcad#2879)

An item's result is compared with its state within the bodies' tolerance
(`history::RELATIVE`, 1e-3 of each body's measures). An earlier item kept
within that tolerance leaves its difference in the body (a swept part whose
faces lie a few micrometres off the file's, some mm³ in all), and a later
item that makes the body smaller (a cut) can carry that difference beyond
the tolerance relative to its own result, although its own change and
faces are the file's. The difference is not the same before and after the
item: where it removes a part of the body that was off one way, what is
left can be off the other way (a cut into such a body left it 17.5 mm³
larger than the file's where it had been 8.3 mm³ smaller), so it is not
taken off as it was before the item.

Where the bodies before an item carry a difference from the state before
it and its result does not pair with its state, the result stands for
its state when each body that is off by more than the bodies' tolerance
pairs with a body of the state within the looser tolerance of
`history::CONVENTIONS` (or by a volume a layer of the geometric tolerance
over its area holds; `deviations::beyond_tolerance`), its own change and
faces pass as any item's, and once its result is in the document each of
those bodies lies on its body of the state within the geometric tolerance
(mitcad#224, `geometric::body_distance`, which measures the faces of each
that the other does not have). Each such body then carries its difference
from the state's body on as an accepted deviation does
(`deviations::Offset`, `Importer::carry_within_tolerance`), so that the
items after it and the stored bodies at the end are compared by what they
change themselves. A body farther than the geometric tolerance is not
carried: the item falls back, its note saying so. A later item that takes
the deviating part away does not give its state with the offset and falls
back, as after an accepted deviation.

Tests on synthetic dumps with the mock kernel (`core/import`,
`deviation_tests.rs`): a rounding after one within the tolerance whose
difference is 1.5e-3 of its result stays parametric and keeps the body to
the end; one whose own change is not the file's still falls back.

## A replay the stored bodies replace is not a replayed one (mitcad#3318)

The final comparison runs after the last fallback (`compare_final`): where
the replay's bodies differ from those stored in the file, the stored
bodies replace them first (the base feature *Stored bodies*), and the
bodies compared then match because they are the file's own. Matching
final bodies therefore do not tell a full replay from a replaced one, and
counts that read only them (an import that has no item falling back and
matching bodies is "replayed") counted such replays as full ones.

Each design's report now settles what its replay came to at its end
(`DesignReport::settle_replay`, called by `replay_design`):

- `replay_result`: `matching` (replayed, and the replay's own bodies match
  the stored ones), `replaced` (replayed, but the file's stored bodies
  replace results that differed: brought in by the last step, for items
  that fell back, or for the items after a stop or while the memory was
  low), `differs` (replayed without fallbacks, its bodies differ from the
  stored ones) or `not_replayed` (no item came in as a feature, or the
  replay made no body and the last step brought every stored body in).
  The file's own base features (stored bodies in the file too) are not
  fallbacks of the replay. `ReplayResult::is_full` is true for `matching`
  only.
- `replaced` (present when the result is `replaced`): `bodies`, the places (from 1, in the
  report's `bodies` order, the order the file stores them in) of the
  stored bodies the last step brought in; `taken_out`, the replay's bodies
  it took out; `sheets`, the stored surface bodies it brought in;
  `fallbacks`, the timeline indices of the items that came in as stored
  bodies; `first_deviation`, the timeline index of the first item whose
  result deviates from the file's (it fell back, its bodies did not match
  the history state after it, or it took or kept a deviating result;
  absent where the file's history does not show it); `cut_short_at`, where
  a stop or low memory made the rest take the stored bodies.
- `history.flat_patterns` (absent for none): the flat patterns the file
  keeps in assets of their own, which are no bodies of the design and are
  left out of the states and the stored bodies compared with the replay
  (mitcad#4318, [sheet metal](f3d-sheet-metal.md), *Flat patterns kept
  beside the design*).
- `replay_message`: the same in words, by places, with no names, ids or
  coordinates: *Replayed, but the file's stored bodies replace results
  that differed: at the end, stored bodies 2 and 3 of 3 came in. The
  replay first deviates from the file at timeline item 7.*
- Each row of `bodies` the last step brought in has `stored: true`: its
  status is a warning (*came in as the file's stored body: the replayed
  body differed*), not a match.

`replace_bodies_with` is `replace_bodies_as` with what it brought in and
took out. The summary's first line ends with the result, its start kept
as scripts and tests read it: `part.f3d: 12 timeline items: 10
parametric, 0 partial, 0 fallback, 2 skipped; replay replaced by stored
bodies` (`replay matches`, `replay differs`, `not replayed`), and the
next line gives the message (`  replay: …`).

Tests: `core.import-replay`
(`the_replay_result_tells_a_replaced_replay_from_a_matching_one`: the
results, the places, the file's own base features, the message),
`core.import` (`retry_tests.rs`:
`a_replay_whose_body_the_stored_one_replaces_is_not_reported_as_replayed`,
an extrusion replayed exactly against a stored design with a second body no item makes, which
the last step brings in: every body then matches, the replay is
`replaced` with stored body 2), `core.import-base` (the verdict and the
rows) and `outcomes.rs` (an assembly's part).

A cut pasted into the component it was cut from showed what the last step
had hidden: the history keeps the body cut and adds its copy in the
item's state (mitcad#1175, the item is that copy), but where the file's
design no longer holds the body cut (its stored body is not in the stored
design, or its record took it out), the replay kept it to the end and
only the last step took it out. Now its stored body leaves the history's
states from the item's on (`Importer::retire_cut_source`, as a removal's
does), where the item's state holds it by its record and a body more than
the replay for each body cut, and the item is the copy with the bodies
cut taken out (`remove_body`), checked against that state: the replay
ends with the design's bodies itself. Test: `core.import`
(`body_tests.rs`,
`a_cut_whose_body_the_design_no_longer_holds_takes_the_body_out`); a cut
without body records, or one the design keeps, is the copy as before
(`component_tests.rs`).

## A rounding whose corners meet does not stop the import (mitcad#4090)

A reporter's design (a hinged cover in three bodies, 86 timeline items,
its sizes given as formulas of a few parameters) was said to stop at its
first rounding, Fillet3. The import does not stop there, in the 0.85
release or on dev: Fillet3 falls back to the file's bodies at its place
and every item after it is replayed. The application's File › Open runs
the same import (`import_f3d_timeline`, as `mitcad-cli import-f3d`).
What a person saw was the item's note and the end of the import: the note
gave a guess's error ("There are no suitable edges for chamfer or
fillet"), and a stored-bodies step at the end took three replayed bodies
out.

**Fillet3, the first deviation.** It rounds the edges of a 4 mm plate (an
L-shaped prism: the plate and a wall along one of its sides) by
`CoverThickness / 2` = 2 mm: the plate's bottom rim, its top rim on the
three sides away from the wall, the two 4 mm corner edges at its far end,
and the wall's outer foot. The replay's body before it is the file's state
(Extrude4 verified at 7.6e-13), and the retry on the file's own state
fails the same way: the cause is not upstream. The roundings at both ends
of each 4 mm corner edge meet with none of the edge left between them.
The kernel's rounding cannot build that, and the exact construction of
such roundings (`geometry/src/cored_dressup.cpp`, mitcad#1954) takes only
a prism whose rounded faces have every outer edge between them rounded and
whose faces left alone bound the whole section. Here the wall's outer face
is rounded at its foot but not along its two ends, and the wall's inner
face, which the rounding leaves alone, is a concave side of the section.
To be parametric, that construction must take such a prism (a follow-up
ticket). Until then the existing fallback takes the file's bodies.

**The item's note** (`decoded_cause`). Where the kernel fails on the
file's own (decoded) definition, its error now leads the note, before the
guesses' errors ("…; the other definitions: …"), as a decoded failure did
before only where the guesses merely missed the state. Fillet3's note now
says that the roundings of the corners at both ends of an edge meet.

**Extrude22, a symmetric extent with a negative distance.** Its distance
is `-CoverThickness / 2` (-2 mm). The model refused a negative symmetric
distance ("extrude distance must be greater than zero, got -2"), so the
item fell back, the four small hinge bodies it joins stayed apart, and the
last step took three of them out. A symmetric distance now goes both ways
by its size (`Extent::Symmetric`, `symmetric_size` in
`core/model/src/features/extrude.rs`): turned round, the same extrusion is
the same solid. Zero is refused. Extrude22 is parametric and verified, and
no stored-bodies step takes bodies out at the end.

The import lab (this branch) against the 0.85 release:

| Group (86 items) | 0.85 | This branch | Cause of the gap |
|---|---|---|---|
| items parametric | 77 / 81 | 78 / 81 | Fillet3 (above); Fillet13 rounds edges beside an earlier rounding's narrow face (edges 0.644 mm long), which it would take away, and the kernel's rounding cannot take a face away (the retry on the file's state 52 fails the same way); Extrude76 cuts texts in a font that is not installed, whose substitute's letters are not the file's (21.5 % of the cut's volume off) |
| feature inputs read | 46 read, 5 inferred, 8 unknown | 47 read, 5 inferred, 8 unknown | |
| sketches imported, on the right plane | 18 / 18 | 18 / 18 | |
| linked curves as projections | 464 / 486 | 464 / 486 | curves kept as fixed reference geometry: no single edge of the replay follows each |
| placements correct, visibility | 1 / 1, hidden bodies 1 / 1 | the same | |
| parameters as expressions | 281 / 281 | 281 / 281 | |
| suppressed items with their definition | 5 / 9 | 5 / 9 | Chamfer4's edge has a face not in the history (decoder); R-Pattern3, R-Pattern4 and Combine10 have only guesses, which need a history state that a suppressed item does not have |
| bodies taken out at the end | 3 | 0 | |

Tests: `core.model.features-profile`
(`symmetric_negative_4090_tests.rs`), `core.import`
(`deviation_tests.rs`,
`the_note_of_a_deviating_result_says_why_it_was_not_taken`) and
`cli.f3d_reported_cover_rounding` (the design from
`MITCAD_MITCAD_REPORTED`: no stop, Fillet3's note, Extrude22 parametric,
the outcome counts, the formulas' expressions and values).

## A cut whose sketch cannot give its stored result (mitcad#4649)

A profile made before a later edit of its sketch keeps records of the
curves it was made with. Where the edit took such a curve away, the file
keeps no geometry of it, only its ids in the profile's records, while the
history keeps the item's result. The import tries the sketch's regions as
they are now (the decoded selection and the regions the history suggests,
alone and together). Where none of them gives the result the file stores,
no profile in the file rebuilds it: the item keeps the
bodies the file stores for it (its fallback), and the import report says
why in words and what is missing, e.g. "no profile in the file rebuilds
its stored result: the curve its profile names is no longer in its sketch
(the sketch was edited after the item was made), and no region of the
sketch the import tried, alone or with others, gives that result". The
base feature that stands in for it carries the same text. The rule holds
for every extrusion and revolution whose profile lost curves of its
sketch (all of them or some: "2 of the 5 curves its profile names are no
longer in its sketch"), a cut, a join or a new body; nothing in it is
keyed to one design (`stale_profiles` in `core/import-replay`).

Where a definition failed otherwise (the geometry kernel failed on it, its
time ran out, a decoded definition built another result), that error
stays the cause in the note: a profile none of whose curves the sketch has
is said before it (mitcad#379), and a profile that lost only some of its
curves leaves the note as it was.

A profile can also stop closing with every curve still in its sketch
(mitcad#5112): a curve of it was shortened, or a projected one follows an
edge that a later change of the model cut. The import closes such a gap with
a line, which often gives the item's result (mitcad#3766). Where the result
is not the file's, the item is broken in the design itself: the original
application cannot solve it either and keeps its result from before the
change. The item keeps that stored result, and its note says "the item is
broken in the design itself: its profile no longer closes, because its
sketch or the model changed after the item was made, and the result the file
stores is from before that change" (`OPENED` in `stale_profiles`, told by
`opened` in `core/import-replay/src/profiles.rs`: every curve the loop names
is in the sketch, and a gap is wider than the import's geometric tolerance).
The case it was made for is a pipe elbow's quarter-turn revolution (content
id `0e1db50b`, Revolve1, item 50) of an arc and its chord, both projected
edges of a socket's end face that a later cut notched: the profile as it was
adds 47926 mm³ at the face's place now, the file's result 45471 mm³ about 3 mm
back in the socket. Its row in `tools/cli/f3d-designs/` names it `broken in
the design:`. Tests: `core.import` (`opened_profile_5112_tests.rs`).

The case it was made for is a full-turn revolution cut of a backup design
(Revolve2, item 34; content id `920a1cef`): its one profile record names
a curve its sketch no longer has, and the sketch's two linked closed
splines are older than the ring they cut (one an oval section of its
cavity, where the exact section is a circle, the other no section of it).
Neither region, nor both, cut about the axis gives the file's state. It
came in as the stored bodies before, with a note that said the history
keeps its result and then that its result is not in the history; it
comes in the same way, with the note above.

Tests: `core.import` (`stale_profile_4649_tests.rs`: an extrusion whose one
profile record names a curve the sketch no longer has, against a history
state no region gives, comes in as the stored body with that note).

## Stored states cleaned of faces narrower than the tolerance (mitcad#4822)

An operation of the file can leave bands in its stored bodies: faces
between two edges that run within micrometres of each other, whose
outlines may even cross. The geometry kernel's checker finds such a body
invalid, and the items replayed on it fail on the bands, not on their own
definitions. Owner's decision (14.12.2026): before items run on the
bodies of a history state (a fallback's or a retry's base feature,
`Importer::fallback_to_as`), the import takes every face narrower than
the geometric tolerance (`geometric_tolerance`, 0.01 mm by default,
mitcad#224) out of them and turns it into one edge, on a new body (the
stored body is not changed; `Kernel::clean_sliver_faces`,
`geometry/src/sliver_faces.cpp`):

- a face is narrower than the tolerance when every point sampled along
  every edge of its outline lies within the tolerance of another of its
  edges (both sides of the band within the tolerance of each other along
  its whole length) and its area is at most the tolerance times half its
  perimeter; a face wider somewhere stays, with no exception for a band
  a little wider than the tolerance;
- such a face is a sliver to take out only where the shape check
  (BRepCheck) finds its solid invalid at it: on the face itself or on a
  wire, edge or vertex of its boundary. A valid solid stays as the file
  stores it, its narrow faces with it: they are faces of its own (the
  small components of a reported design, valid solids with dozens of
  faces under 0.01 mm wide, came in with them taken out, and their next
  items no longer matched the file's history, before this rule);
- the face is taken out of its shell and the faces around it (those that
  share a vertex with it) are sewn within the tolerance (OCCT's sewing,
  local to them): its two sides become one edge, its ends' vertices one
  vertex, and an edge of a face around it not longer than the tolerance
  goes; the shell must close again, else the body comes in as the file
  stores it (the trace says why);
- the faces keep their names; the faces taken out lose theirs.

The stored bodies brought in at the end of the replay, which no item runs
on, stay as the file stores them. A cleaned body counts as its state's
body when the bodies are brought to that state again
(`Importer::same_as_cleaned`, in the pairing of `replace_bodies_with` and
`pair_within`): it has fewer faces than the stored body and would
otherwise never be the same solid, and another base feature would bring
the same state in once more before the next item. The first modelling
item that runs on a cleaned state (not the item whose own fallback
brought it) says so in its note, "the stored state it ran on was cleaned
of N faces narrower than the import tolerance", and in the report's
`cleaned_faces`; each stored body's faces count once. A stored body is
known by its id, or, without one, by where it comes from (one state's
body; `StoredKey`), so a body without an id is also cleaned once. With
`MITCAD_IMPORT_TRACE` the trace lists each face taken out, and each kept
up to four times the tolerance wide, with its width and length.

Tests: `geometry.sliver_faces` (a ring of bands 0.004 mm wide between two
blocks and a band round two cylinders, their surfaces moved off their
edges so that the solid is invalid at them, taken out, one valid closed
solid with the faces' names, the body cleaned not changed; the same bands
in a valid solid kept; bands 0.03 mm wide kept) and `core.import` (`sliver_faces_4822_tests.rs`: a fallback's stored
state with a narrow face, the join after it runs on it without the face
and says so; a state without one comes in as it is).

### Rank 153: a cut and a rounding on the cleaned states (mitcad#5050)

The case the cleaning was made for is a backup design (content id
`920a1cef`; `6418ebb1` is another version that imports the same).
Revolve2 (item 34) keeps the stored bodies (the section above it). Its
stored state 13 has five faces along the ring's cavity whose outlines
cross themselves; the shape check finds self-intersecting wires and a
shell it cannot orient (mitcad#4570). Their areas and average widths
(area over half the perimeter) are:

| face | area | edges | average width | edge tolerances |
|---|---:|---|---:|---|
| a | 0.0172 mm² | four of 4.35 mm (two arms) | 0.0020 mm | 0.002 to 0.003 mm |
| b | 0.0228 mm² | four of 4.35 mm (two arms) | 0.0026 mm | two crossing sides 0.088 and 0.091 mm |
| c | 0.0230 mm² | four of 4.15 mm (two arms) | 0.0028 mm | 0.003 to 0.005 mm |
| d | 0.0077 mm² | 4.15, 3.62, 0.53 and two of 0.345 mm | 0.0017 mm | 0.0001 to 0.003 mm |
| e | 0.1499 mm² | 8.39, 8.47, 4.62 and 4.60 mm | 0.0115 mm (0.018 over its sides) | one side 0.458 mm |

Face e is no band narrower than the tolerance: its area is over the
tolerance times half its perimeter (0.1499 against 0.130 mm²). It stays,
as the owner decided (no exception, no raised tolerance).

**Imported on the cleaned states (bundle-dev-961)**: 45 of 50 items
parametric, 4 fallback (items 34, 36, 37 and 42), 1 skipped. Both items
stay unsolved:

- **Extrude7 (item 36)** runs on state 13 cleaned of 2 faces, so three of
  the five stay: face e and two of a to d. The width of a band
  (`band_of`, `geometry/src/sliver_faces.cpp`) is the largest distance from
  17 points along each edge's 3D curve to the nearest other edge's curve,
  not the average. A band whose sides lie within the tolerance on average
  can therefore be wider at its widest point, or where an edge's 3D curve
  lies off the face by its tolerance (face b's two crossing sides have
  0.088 and 0.091 mm). The log does not say which two stayed or how wide
  they measured; the trace says it (`MITCAD_IMPORT_TRACE`: each face
  taken out and each kept up to 0.04 mm wide, with its width and length).
  The disk's cut (radius 23.64) through the cavity changes the faces beside
  the bands that stayed. Its result has a face whose outline crosses itself
  (`BRepCheck_SelfIntersectingWire`), on a face the cut made or changed.
  That is not a fault of the target's own, which a boolean takes
  (`inherited_faults_only`, mitcad#4512), so the result is refused. The
  item's other definitions (single regions) run out of the item's time.
  Whether face e alone would stop the cut, with a to d gone, is not known:
  in this import two of them stay with it.
- **Fillet4 (item 42)**: Fillet1 falls back (mitcad#5042) and brings
  state 15 cleaned of 1 face. Extrude8 and Fillet3 replay on it, so
  Fillet4 runs on bodies that match the file's state 17. Its retry on that
  state replaces nothing, so it runs the same way again. Its first
  definition (the eight edges, two loops) takes the item's whole time
  (60 s in the bundle check). In the OCCT lab on state 17 (mitcad#4570),
  the loop of five runs along the spline face's two 0.53 mm edges at the
  slivers' corners (face d's short edge and its twin). There the walk ends
  in a twisted surface or gives a body tens to thousands of mm³ off, and
  all eight edges together take 23 s and leave an open shell. Those edges
  are not narrow faces, and the cleaning does not take them out.

What would make them parametric: for Extrude7, the bands of state 13
narrower than 0.01 mm along their whole length all taken out, and the cut
then run on the state with face e alone. That first needs the widths the
trace prints, to see whether a band stays rightly (wider than the
tolerance at some point) or the width is measured wrongly (an edge's 3D
curve off its face). For Fillet4, a rounding whose walk gets past the
0.53 mm corner edges of the spline face of revolution.

The narrow test on the stored design
(`cli.f3d_cleaned_stored_states` until mitcad#6053, then run by
`cli.f3d_frame_corner_roundings` on its import of the same design) holds the items as they
are, so that a change to either shows:

- the import reaches its end (50 items);
- Revolve2 keeps the stored bodies, with the note that no profile in the
  file rebuilds its stored result;
- Extrude7 falls back on state 13 cleaned of 2 faces (`cleaned_faces` and
  the note), with the note that a face of the cut's result has an outline
  that crosses itself;
- Fillet4 is parametric and verified against the file's state after it
  (since mitcad#5263, below; before, it fell back and its note was
  printed);
- the other items are as they are: parametric, with Fillet2 (item 40)
  skipped. Fillet1 (item 37) belongs to mitcad#5042: its outcome is
  printed, not checked.

#### The bands measured on their faces (mitcad#5157)

The width of a band is the largest distance from points along each edge to
the nearest other edge of the face. Up to mitcad#5157 it was measured only
between the edges' 3D curves. An edge's 3D curve may lie off the face by
up to the edge's tolerance, and face b's two crossing sides have 0.088 and
0.091 mm: measured between their 3D curves, face b can be several times
wider than its own outline, or over the 0.04 mm up to which kept bands are
listed at all.

Now, where the 3D curves give no band within the tolerance and an edge of
the face has a tolerance over it, the face is measured on its surface as
well, between its edges' curves on the face (its own outline), and the
narrower width counts. The tolerance is not raised: the same 0.01 mm
decides, and a band wider than that anywhere along its outline stays.
Before the sewing, the edges of such a band whose tolerance is over the
import tolerance get 3D curves along the band's outline, on the copy the
new body is made of. The sewing joins the band's sides by their 3D curves
and within the tolerance only. Without the new curves, a band measured on
its face could never be sewn shut, and the whole body would stay as stored.
Each edge keeps the tolerance it had in the file.

The area rule now applies to the decision itself: a face is taken out only
where its area is at most the tolerance times half its perimeter, as
`sliver_faces.hpp` defines a band. Before, that bound was checked only
against the listing width, four times the tolerance. Face e (0.1499
against 0.130 mm²) stays by it, whatever its width at the sampled points.

Each trace line (`MITCAD_IMPORT_TRACE`) gives the face's width, its length
and its area in mm², so that faces a to e can be told apart by their
areas. Where a face was measured on its surface, the line also gives the
width between its edges' 3D curves ("over 0.04 mm" past the listing
width). A shell that does not close again after its bands are taken out
gives the same lines after its words. `cli.f3d_cleaned_stored_states` now runs
the import with the trace on and always prints these lines, so each bundle
check shows the widths the cleaning measured on state 13 (first wanted
item).

The bundle check's run (bundle-dev-984) measured state 13 so. Each band is
given as its width at its widest sampled point, its length (half its
perimeter) and its area:

| width (mm) | length (mm) | area (mm²) | outcome |
|---|---|---|---|
| 0.01148 on its face (0.01148 between its edges' 3D curves) | 8.705 | 0.01809 | kept: wider than the tolerance |
| 0.03684 on its face (0.03684 between its edges' 3D curves) | 5.392 | 0.04644 | kept: wider than the tolerance |
| 0.01176 | 8.298 | 0.02853 | kept: wider than the tolerance |
| 0.005875 | 8.707 | 0.01794 | taken out |
| 0.006399 | 4.495 | 0.009813 | taken out |
| 0.006994 | 3.417 | 0.01342 | kept: the shape check finds nothing wrong with it |
| 0.0000837 | 0.3864 | 0.0000190 | kept: the shape check finds nothing wrong with it |

The face of 0.1499 mm² is not listed: somewhere it is wider than 0.04 mm.

Measuring on the face changes nothing on this design. The two bands with
loose edges measure the same on their faces as between their edges' 3D
curves, to four digits: their edges' 3D curves lie on their faces. So
state 13 is still cleaned of 2 faces, and Extrude7 still falls back. Its
cut's result has a face whose outline crosses itself.

- Extrude7: unsolved. Its cause is the bands that stay because they are
  wider than 0.01 mm at a point: 0.01148 mm (1.5 µm over the tolerance),
  0.01176 mm (1.8 µm over) and 0.03684 mm, besides the face of 0.1499 mm²
  that the owner's rule keeps. The owner's rule (no raised tolerance; a
  band wider than 0.01 mm at some point stays) keeps them. Taking the two
  bands only micrometres over the tolerance out as well would be a change
  to that rule, which is the owner's decision.
- Fillet4 falls back, unsolved. Its eight edges include the loop along the
  spline face's two 0.53 mm corner edges where the slivers end (face d's
  short edge and its twin). In the OCCT lab on state 17 (mitcad#4570),
  the walk along them ends in a twisted surface, or gives a body tens to
  thousands of mm³ off the file's −13.4 mm³ change. Those edges are no
  narrow faces, so the cleaning keeps them. Making Fillet4 parametric
  needs a rounding whose walk gets past them: a change in OCCT's blend
  walk, which is a port patch's work, not this ticket's. (Done by
  mitcad#5263, below.)

Unit test: `geometry.sliver_faces` ("a band whose sides lie off it"). The
blocks with a 0.004 mm slab have their bands' surfaces moved off as
before. The top band's two long sides also get 3D curves moved 0.044 mm
apart (tolerance 0.03 mm), their curves on the band's surface stored as
they were (a curve on a plane that is not stored is the 3D curve projected
onto it, which would move with the 3D curve). Measured on its face, that
band goes too (4 faces taken out). The result is one valid closed solid of 10 faces with
the blocks' volume, and the body cleaned keeps its curves and tolerances.

### Rank 37: roundings at a web's needle tips and across a junction sliver (mitcad#4024)

A backup design (content id `9e53857a`): a tube with a tube arm and a
triangular web between them, the web's outer face tangent to both tubes,
its tips needles exactly on the tubes' end circles. Two of its 28 items
fell back in the kernel's rounding, also on the file's own states; port
patches 4024 and 4024b (`third_party/vcpkg-ports/docs/opencascade-patch-tests.md`)
make them.

- Fillet2 (item 14, 0.5 mm, run as the import runs it: the convex edges
  first, then the concave chains on that result). Each tube's end circle
  is a closed edge whose only vertex is the needle tip, and round the tip
  the tube's cylinder is met twice. OCCT's corner of more than three
  roundings did not take that ("Failed to find edge"); it now meets the
  circle twice, once for each end of its rounding, and closes each tip
  with a plate of seven sides, every rounding set back by the same
  distance. The file's own corner is a vertex blend of nine edges set back
  otherwise (the end circle's rounding 0.5 mm below the tip and 4.2 mm
  above it): the bodies differ there by up to about 1.3 mm, which the
  design's row names (`surface deviation`).
- Fillet4 (item 27, 1 mm): the rim of a 45 degree cut through the tee's
  corner, a closed chain across two slivers of the tubes' junction
  rounding narrower than the radius. The contact line on the cut plane
  folds over itself there; the walk stopped at the fold ("Path failed!").
  The chain is now computed at its folds, each widened to where its
  swallowtail crosses itself, so the pieces beside the fold cut each
  other.

Both were made in the OCCT lab on the import's dumped state bodies. The
design stays out of `f3d.corpus_designs` (its row's `out of the test`
line): in the import with port patch 4024b, Fillet4 came in parametric,
but Fillet2 ran 60 s and fell back, and so did the cuts of items 10 and
17 (item 10's cut through the joined pipes' degenerate seam,
`f3d-rounds-2.md`). The final body had 49 faces against the file's 45.
It returns with all 28 items parametric once those three are.

Item 10's cut had come back to its state before mitcad#3982: since
mitcad#4417 the boolean's clean-up (`single_curve_seams`,
`geometry/src/boolean.cpp`) left every edge a face uses once as the
operation made it where the two faces meet tangentially, and the edge of
mitcad#3982, the merged seam line with the same curve twice on the tube's
cylinder, is tangent (the web's flat face lies on the cylinder there). So
the seam of no width was back and the cut through the tube removed
nothing. A tangent edge whose two curves lie on each other now gets one
curve again; the tangent edges of mitcad#4417, with two curves a period
apart, stay. Items 14 and 17 come after that cut. The design's row is
back in `f3d.corpus_designs` as a diagnosed design with a body trace: the
bundle check prints each item that is not parametric with its trace lines
and where the final body leaves the file's history states, without
failing, and the next round reads from it whether items 14 and 17 come in
with the cut.

#### Fillet4's walk past the 0.53 mm edges (mitcad#5263)

Fillet4 rounds with 1 mm the eight edges where a plane (778.7 mm²) cuts
across the tube of a spline face of revolution that is closed in both
directions (265.1 mm²). The two loops go round the tube: one of five
edges (0.53, 8.90, 0.53, 3.62 and 3.62 mm) runs over the face's seam of
revolution, the other has three (4.15, 4.15 and 8.90 mm). Both loops are
smooth and tangent at every vertex. In the OCCT lab, on the file's own
stored state 17 (32 faces, 9 faults of its own at its three slivers), the
rounding failed for two reasons, both in OCCT:

- **The guide turned back on the first 0.53 mm edge.** A rounding round a
  closed loop walks along a guide curve joined from the edges' curves.
  The join matches each curve's speed to the one before it, so the ratios
  of each edge's speeds at its two ends multiply round the loop. The
  closure was left with all of them: the guide ran 24 times as fast at
  one end as at the other (one edge's curve is 42 times as fast at its end
  as at its start). One edge of the loop is not C2, and a loop with such
  an edge has its closure's knot taken out within a tenth of the guide's
  length. Under that speed difference, this bent the guide into a turn
  back 0.1 mm long on the 0.53 mm edge after the closure (its tangent
  turned 175° from the edge's). There the sections stopped moving along
  the guide and the walk dragged: the first piece ended after 18 points,
  where the contacts moved 0.9 mm while the guide's parameter moved 0.003.
  The walk was then run again without its controls and left a twisted
  surface of 158 350 points (14.7 s for the loop alone).
- **The spline face lost the cut's side of its outline.** After the
  rounding, the spline face is rebuilt from its pieces of outline. Where
  the piece along its seam of revolution meets the piece along its other
  seam, at one vertex, the rebuild found no edge to go on with. The
  direction in which a seam closes the face was told from its curves on
  the face only when they are lines, and this face's seams have spline
  curves. The loop of the cut's side was left out: the loop of three alone
  gave a face that is not closed, the loop of five a face of −25 mm².

Port patch 5263
(`third_party/vcpkg-ports/opencascade/5263-chfi3d-closed-guide-speeds-and-topopebrepbuild-spline-seam-direction.patch`)
fixes both. A closed guide whose speeds at the closure differ more than
its longest edge is longer than its shortest (here 24 against 16.9), and
more than twice, is joined again from the edges' approximations of chord
length, which run at about the same speed everywhere, and is kept where
its speeds at the closure meet closer. A loop whose speeds differ less
keeps its guide as before. A seam whose curves on its face are not lines
closes the face in the direction of the offset between its two curves.
With the patch, in the lab on state 17:

| | before | with the patch | the file's state after Fillet4 |
|---|---|---|---|
| all eight edges | 14.4 s, not valid | 0.2 to 0.36 s, valid | |
| faults added to the input's 9 | twisted surface, open shell | none | |
| faces | | 34 | 34 |
| volume (mm³) | | 26547.8 | 26547.8 |
| the plane's face (mm²) | | 729.984 | 729.982 |
| the spline face (mm²) | | 223.82 | 223.82 |
| rounding faces (mm²) | | 34.1966 and 34.1968 | 34.1893 and 34.1914 |
| rounding faces off the other body | | 0.00109 and 0.00128 mm | 0.00132 and 0.00117 mm |

Each start edge of the loop of five gives the same rounding. The import
runs Fillet4 on its replay of state 17 (state 15 cleaned of 1 face, then
Extrude8 and Fillet3, within 2 µm of the stored body), not on the stored
body.

With the patch alone, the bundle check (bundle-dev-999) still had Fillet4
fall back, now in 4 s per definition instead of the item's whole time.
The note: "the outline of a face of the result crosses itself", naming no
face the rounding made. In the lab on state 17 the rounding's result has
exactly the input's faulty faces: the three slivers of 0.0172, 0.0228 and
0.1499 mm², the same faces, their outlines crossing themselves as in the
input, and no other fault. MitCad took a result with a fault of its
input only where the faulty face had only unchanged faces beside it
(`detail::inherited_faults_only`, mitcad#4512). The slivers lie at the
corners of the 0.53 mm edges, beside the spline face the rounding
rebuilds. Since mitcad#5263 only a faulty edge is held to that: OCCT's
checker finds a face's faults in the face itself (its outline, its
wires' orientation), and marks a face for its faulty edges, which are
still refused beside a changed face. A faulty face of the input left as
it was is now inherited whatever lies beside it
(`geometry.cut_keeps_faults_of_its_target`: a cut beside the faulty
face is taken, a cut beside the faulty edge is still refused). The bundle check of
`cli.f3d_cleaned_stored_states` shows its outcome, which the test now
expects parametric and verified. Its port test is `geometry.port.5263`
(`geometry/tests/port/p5263-closed-loop-guide-and-spline-seam.cpp`).

## Preserve parametric history (mitcad#7372)

With `Options::preserve_history` there are no fallbacks
(`Options::falls_back`): an item that does not give its state stays with
its definition (`core/import-replay/src/preserve.rs`).

- **While the replay's bodies are the file's** (`Importer::in_step`) an
  item is replayed and checked as always. A result that deviates is kept
  and carried, so that the items after it are still compared.
- **Once they are not** (an item before it failed, or gave something
  else), the design alone cannot tell which definition is the file's nor
  what its picks are. The item is then tried on the file's stored state
  before it, in a trial (`Importer::trial`): the stored bodies come in as a
  base feature, the item runs on them, and everything is undone. Only the
  definition is taken out of the trial, its picks renamed (`Found`,
  `preserve/names.rs`): the face of the design the stored face lies on;
  the face a failed rounding or bevel will make, by the faces beside it;
  the face a failed item made in its own trial. A pick that is none of
  them, or that two would fit, gets `FaceName::unresolved`, a name no
  geometry has.
- **The definition is added for good** (`Importer::keep`), built or
  failing: `Outcome::Failed` with the feature's error, else `Parametric`
  with the note that its result is not the file's or was not compared.
- **A placeholder** (`Importer::unsupported`) stands for an item no
  definition is read for and for one that was not tried: the kernel hung on
  it, the import was stopped, or its time or memory ran out.
- **Stored bodies come in** only where they are the item's own translation
  (`Importer::stored_in_file`: a base feature, bodies pasted or derived
  from a design that is not at hand).

Limits: a sketch made by projecting faces and a 3D sketch lifted off its
plane edit the design while they are translated, so their trials are not
taken along, and the item is read on the design as it is. An item after a
gap costs a trial on a stored state, which a long timeline with an early
failure pays for each item.
