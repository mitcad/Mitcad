# mitcad-sldprt: the .sldprt and .sldasm reader

`core/sldprt` reads `.sldprt` parts and `.sldasm` assemblies for the
import (mitcad#2929; `core/ffi-imports/src/sldprt_import.rs`, the
[`import_sldprt` command](../model-api/src/reference/README.md)): the
containers, a part's configurations and the bodies each keeps (XT data,
read and converted by [core/xt](../xt/README.md)), an assembly's
components and their placements, and a part's feature history as the
import's design dump ([The feature history](#the-feature-history),
mitcad#2930).

| Module | Contents |
|---|---|
| `container` | The compound file (`mitcad_cfb`) and the record container; compressed streams; the compressed blocks that hold XT data. |
| `part` | Configurations; each one's bodies (its partition, else its imported features' bodies, else its imploded body stream). |
| `implode` | The "implode" compression of the oldest saves' body streams, decompressed. |
| `assembly` | The instance tree: files, models, references with their placements. |
| `write` | Both containers, parts (a layout part too) and assemblies, for tests. |
| `mates` | An assembly's mates: kinds, each side's component placement and geometry ([Mates](#mates), mitcad#2930). |

## Containers

- **Compound files** (the format's versions until 2014, the storage
  `_MO_VERSION_7000`): MS-CFB. A stream whose name ends in `__ZLB` is
  compressed: a 16-byte id, its size and packed size, zlib data.
- **The record container** (the newer files, `_MO_VERSION_9000` and
  later): a
  sequence of records, each a 4-byte lead, the bytes `14 00 06 00 08 00`, a
  stamp, the stream's CRC-32, packed size and size, its name's length, the
  name with the halves of each byte swapped, and raw deflate data. A
  record is taken when it inflates to its size and CRC; the directory at
  the end of the file, whose entries look alike, is not.
- **XT data** is kept in compressed blocks inside streams: an int length,
  the block id (`231dd571…`), pieces of an int size, an int packed size
  and zlib data (each piece inflates to 1 MiB at most), two zero ints.

## Parts

- Configurations: `swXmlContents/Features` lists them (`swConfiguration`:
  name, id, `swMostRecentConfiguration` for the active one); without it,
  the `Contents/Config-<id>` streams name them.
- A configuration's bodies are in `Contents/Config-<id>-Partition`: a
  partition transmit (the world and its bodies), then the partition's
  deltas, which the reader leaves. A part whose partition holds no body
  keeps the bodies of its imported features in
  `Config-<id>-FeatureBodies/…` (a count, the feature's name, a block
  with a body's transmit): those are taken.
- The oldest saves (an XT transmit of modeller version 13, schema 13006)
  have neither: a configuration's bodies are one transmit in
  `Contents/Config-<id>-Body`, a u32 length and then the transmit
  compressed with the DCL "implode" format (a byte for coded or plain
  literals, a byte of the dictionary's size, then fixed Huffman codes of
  literals, lengths and distances, read from each byte's low bit; the
  algorithm as zlib's `contrib/blast` describes it). The reader explodes
  it and reads the transmit (mitcad#2929). One part of the test set has
  such a stream.
- A transmit that does not read gives the import one warning, "the
  stored body could not be read:" and why: the modeller version, when it
  is not one whose transmits have been checked to read (13 and 24 to 35,
  `core/xt/README.md#Schemas`), else the reader's reason. The import says
  that the part (or the configuration taken) keeps no bodies only when
  none came in and none failed to read (`PartBodies::warnings`): before,
  a part whose body did not read got both warnings (mitcad#4887).

## Assemblies

`swXmlContents/COMPINSTANCETREE` is an XML tree: `swFile` (each file the
assembly uses, its kind and saved path; the first is the assembly),
`swModel` (a file in a configuration, with its stored box in metres) and,
inside each assembly's model, `swReference` (the model placed,
`swSuppressed`, `swHidden`, `swIsVirtualComponent`, `swTransform`).
A placement is the 16 numbers of a 4 by 4 matrix acting on row vectors
(`p' = p R + t`, the translation in the fourth row); a sub-assembly's
references are relative to it.

## The feature history

`history` (mitcad#2930) reads a configuration's feature tree,
`Contents/Config-<id>-ResolvedFeatures`, into the import's design dump
(`core/import/SCHEMA.md`); `core/ffi-imports/src/sldprt_history.rs` replays it.
The import's report (`mitcad-cli import-sldprt`) gives the features by
kind (translated of read), the features not translated with their notes,
and the replay's own report as the `.ipt` import prints it: the line of
the items' outcomes (parametric, partial, fallback, skipped) and a row
per timeline item with its type, the rows the import lab keeps per file.
A part counts as replayed (`history.replayed`, the "replayed" line of the
report and the corpus test's count) only when its replay is a full one:
`history.replay.replay_result` is `matching` (mitcad#3318, #3429) and
every stored body agrees within the import's tolerance. A replay the
stored bodies replace (`replaced`: an item fell back, or the last step
brought a stored body in for a replayed one that differed) is undone and
the stored bodies come in, though every body then matches the file's; the
undone replay leaves no step on Redo (mitcad#6674).
A part that keeps no body has its history replayed only where the
history holds sketches and no feature that makes or changes a body, its
other features (construction planes) all translated, every sketch read
whole (no entity unread, no curve left out) with a curve at least, and
no picture placed in a sketch, which the history leaves out
(`sketches_only`, a layout part: a drawn outline): nothing else checks
its sketches, which are the whole design. Its full replay is kept
where it makes no body either (its "bodies stored" check passes then).
Any other part without bodies is not replayed: there is nothing to
compare its bodies with (`the part keeps no body to compare its history
with`).

- **The tree's nodes** (`history::archive`): the stream is an object
  archive whose objects carry no length, so it is not walked object by
  object. Every named node (folder, plane, sketch, feature, dimension)
  starts with its name: the name class's tag (the one before the
  stream's first string), `ff fe ff`, a u8 length, UTF-16. Its class is
  declared right before it (`ff ff`, schema, length, ASCII name) or is a
  later object of a declared class (`0x8000 | index`); indices grow in
  declaration order, which ties each reference to its declaration, the
  default name (`Sketch`, `Fillet`, `Imported`, the planes also by older
  and by Spanish and French names: `Top`, `Planta`, `Dessus`, …) choosing
  where the order leaves a choice. The references are tied all at once
  (`archive::resolve`): by their indices they take declared classes in
  declaration order, each class one index, none declared after the
  reference's first node, no name contradicting its class; of those
  assignments the ones fitting the most names count, a reference with a
  suggesting name taking its class in the one that ties the latest classes
  to the latest references, one without only where all agree (one at a
  time, a circular pattern's angle took the integer class declared last,
  which left a later fillet, whose class lies between, of an unknown type,
  mitcad#2929). Russian parts' default names are
  known too (`Сверху`, `Эскиз`, `Скругление`, `Листовой металл`, a
  hole's parameters `Диаметр …`, `Глубина …`), and a name no default
  name matches suggests the class of an earlier node named alike but for
  its numbers (`Основание1`, `Основание2`; `Диаметр отверстия Ø6.1
  (6.1)1`, `Диаметр отверстия Ø3.0 (3)1`): a sheet metal part of the
  record container with Russian names had 84 nodes of an unknown type,
  its two default planes and three of its base flange's four bends among
  them, and its history was never replayable (mitcad#4551, GitHub #1529;
  `cli.sldprt_feature_dimension_reported` on the reporter's part, under
  `MITCAD_MITCAD_REPORTED`: its "feature history:" line and its replay,
  mitcad#4797). Hole wizard holes are known by their hole
  type too (`CBORE for M8 …`, `CSK for M5 …`, `CBORE SLOT for …`, `Ø5.2
  (5.2) Diameter Slot1`, Italian `Foro …`), Italian planes by `Piano …`,
  and an extrusion's name allows every class the corpus declares at it
  (older saves' `moBoss_c` and `moCut_c` beside `moExtrusion_c` and
  `moICE_c`; `Extrude-Thin` also `moBossThin_c`): such holes, a plane an
  Italian part shares a class with, and an older part's later extrusions
  stayed of an unknown type (mitcad#2930; on the corpus, 34 nodes change,
  13 holes, 7 planes and 2 extrusions from no class, 12 extrusions
  between extrusion classes, none of another kind). A feature's code tells
  classes apart too: its lowest bit is set for a split line and a chamfer
  and never for a fillet, a draft, a point, an axis or a coordinate system
  (the declared nodes of 1598 parts); a feature whose low 16 bits are 0 and
  whose class stays open among planes, axes, points, coordinate systems
  and annotations alone changes no body whichever it is
  (`archive::REFERENCE_GEOMETRY`; the coordinate systems of NIST's CTC 2,
  CTC 4 and FTC 8 named after their datums, `DEF`, mitcad#2930). A node whose class stays unresolved
  changes no body when its default name says so (a plane, a folder's end,
  an attribute, a parameter, a coordinate system, a reference dimension
  `RD2`, an equation's `Value`). A name of digits alone is a parameter's
  only where the node has no feature id (`ff ff ff ff` after its code): a
  cut the user named `1` is a feature (seven bars' first slot pocket was
  left out with it, mitcad#2930). After the name a u32 and a u32 whose low 16 bits are `0x140`
  for an extrusion that adds material and `0x1ca` for one that cuts.
  A dimension node's value follows its name after 16 bytes, an empty
  string in newer files and a u16 (metres or radians).
- **Sketches** (`history::sketch`): every entity is a record after a
  17-byte header `ff ff <colour> <v> ff×4 <line style> ff ff 00 00 80 bf`
  after a number (running on through the part, -1 on helpers); the third
  kind word after it is 2 on construction geometry, and bit 3 of the u32
  20 bytes after the header is set on all construction geometry (also a
  centre rectangle's diagonals, whose kind word is 1); at 31 bytes the
  double 1.0, in newer files 8 zero bytes, then a point (a kind word, x,
  y in metres) or a segment (start and end point numbers, a u32, -1.0,
  and for an arc its sense and centre point). A point's kind word is
  `1e 00` or `1f 00`, and `12 00`, `16 00`, `1a 00` on other points (a
  sketch fillet's corner, helper points; unread, every later point's
  number ran short and lines joined the wrong points). A record of colour
  word 0 with neither the double 1.0 nor -1.0 in it holds no geometry (it
  is not counted as an unread entity). Points are numbered in
  record order; a circle is an arc whose ends are one point. A spline is
  a segment whose kind word after the -1.0 is 2 (a line's is 0): its fit
  points' handles in a list (`modifSplineList_c`), then its curve as a
  knot vector (a u32 count, non-decreasing doubles) and control points (a
  u32 count, x, y, 0 in metres), the degree the knots less the control
  points less one; it comes in as a fitted spline of that curve (before,
  it was read as a line between its ends: 31 bar parts whose outline is
  two splines now replay). A curve written twice (an arc in both senses,
  a line drawn on a construction line's ends) is kept once, drawn where
  either copy is: a bar's outline closed by a line on a construction
  line's points otherwise stayed open. A thin line (kind words 5, 1, 1)
  without a segment id is an aid the sketch was laid out with, and
  construction geometry, where the drawn curves with an id close on their
  own (`without_drawing_aids`: of the 415 outlines of 1575 parts that do,
  304 have such lines; taken as drawn, one of NIST's FTC 9 cut a sliver
  off the base's outline, and the corner its Fillet1 rounds went with it,
  mitcad#2930). The plane is
  the last block of the sketch's span: a flag byte, the rotation (its
  columns the sketch's axes; absent on the front plane), the translation
  t and the scale 1.0 before a fixed trailer; the plane's origin is −R·t
  (12 of 12 first extrusions on translated planes by their stored box
  centre). A sketch on a face whose axes are turned in the plane keeps
  the face's block, `00 01 00 01`, the turn and an empty translation as
  its last block: the plane is the face's, its axes the face's turned
  (the face's rotation times the turn; 112 sketches of the 241 parts
  with patterns, read before as the turn alone through the origin). The
  turn does not always stand: a profile sketch (not a hole's placement)
  takes the face's own frame where more of its curves lie on the stored
  bodies so (a line on a planar wall square to it, an arc or circle on a
  cylinder about an axis along its normal, within 0.01 mm; also a line
  or circle over an edge a stored fillet or chamfer was made on, either
  reading of one that took its wall away whole, seen along the normal),
  as split collars' slot sketches and a knife part's do, whose cuts the
  stored bodies show material under with the half turn, and chainsaw
  bars' pocket sketches whose chamfers left no wall. A
  picture placed in a sketch (`Sketch Picture3`) is a node of its own
  between the sketch's name and its geometry: the sketch's span runs
  past it (four copies of a plate).
- **An extrusion's end condition**: the first object in its span laid
  out as its class tag, u16 0, u32 0 or 1, u32 0 (1 seen in a
  declaration, `moEndSpec_c`, which is read so too), u16 reversed, u32 0,
  u16 type, 6 zero bytes. The first u32 (at offset 2 after the tag) is 1
  on most extrusions of every type (1,598 of the corpus's 1,623 blind
  cuts with a depth, 0 on the other 25) and does not change the end
  condition; its meaning is not known (mitcad#5234). Type 0 blind, 1 through all, 2 up to the next
  face (MitCad's To Next, `ToNextExtentDefinition`; 8 extrusions of the
  241 parts with patterns, none with a depth), 4 up to a face (a planar
  one by a point inside it and its plane; a cone, sphere or torus by a
  point inside it, `faces::surface_points`: an edge's middle moved
  0.05 mm into the face, to the left of the edge as its loop runs seen
  from outside, and back onto the surface — 8,572 of 8,596 flat faces of
  the 241 parts get a point inside their loops so; NIST FTC 6's boss up
  to a revolution's face), 5 an
  offset from a face (its depth short of the face, towards its start:
  MitCad's to-object offset, negative; the stored bottoms of the 3 cuts
  lie their depths short of the named faces), 6 mid-plane, 9 through all
  both ways (two sides through all; the stored walls of 6 cuts run both
  ways to the body's surface without a bottom, the depth they keep is
  not used; NIST FTC 7's cuts one pad alone from the plane the pad stands
  on, with nothing of it on the one side, mitcad#6526); 3, up to a vertex,
  once, is not translated. Blind and
  mid-plane need a depth: an extrusion without one whose end condition
  read blind took a look-alike of the class (an all-zero object), and the
  first object laid out as an end condition that is neither is taken (a
  through-all cut of another tag). A blind extrusion in a sheet metal part
  (after a base flange, plate or contour, read with its thickness) that
  keeps no depth dimension of its own (no `D1`) has its depth linked to
  the sheet's thickness (`design::linked_depth`, mitcad#5234): each side
  of an extrusion keeps a dimension value record after its end condition
  (`ff ff ff ff`, the value as a double, the u32s 8, 16, 1 and 1, the
  value again; `design::dimension_record`), and the first side's holds
  the thickness; that value, within 0.01 mm of the thickness the sheet's
  faces show, is its depth (the reporter's part of GitHub #1529: a cut of
  a 40 mm square opening with 2 mm corner arcs through its 1.2 mm top
  wall, from the wall's outer face; its
  record keeps 1.2 mm, its sheet metal node's thickness record the same,
  and no `D1`). A blind extrusion without `D1` whose record is not the
  sheet's thickness stays "its depth was not read";
  reversed turns the direction round: adding material goes along the
  sketch's normal, cutting against it (into the material below a face)
  unless reversed (every reversed first extrusion of NIST's models goes
  against the normal by its stored box centre; the cuts on faces of the
  lab parts go in). Found in 2,988 of the corpus's 3,606 extrusions.
  The declared one (after its class name; whatever follows its type, as a
  through-all cut keeps `00 00 01 00 00 00` there: the first extrusions
  of four copies of a part and of a lab part were not read) first, then a referenced one
  that follows ten zero bytes (other objects can share the layout), then
  any. An extrusion of a sketch an earlier feature used too is followed
  by that sketch's instance (`Sketch2<3>`): the extrusion's own
  dimensions and end condition lie in the instance's span, its profile is
  the sketch.
- **An extrusion's start** (`moFromEndSpec_c`, mitcad#5199) is its last
  object: 28 zero bytes where it starts on its sketch's plane, then a u32
  1 or -1 (1,180 of the corpus' about 1,220 declared ones begin so, -1
  after them on 972, 1 on 186; the 1044-face sign's three cuts too: they
  start on their sketch's plane, none offset).
  The declared one is read in place; the others by the class tag the
  last objects so laid out share in two or more extrusions of a stream
  (`contours::start_tag`). Read so, the item's stream data says it
  (`_f3d.extrude.start` 0); a declared one with other bytes (an offset, a
  face: not decoded yet) leaves a note, and the extrusion starts on its
  sketch's plane as before. The other forms the corpus shows (mitcad#5200)
  stay undecoded, as no part shows what their values mean against its
  stored bodies: a double 1e-5 at byte 20 with a u32 0 at byte 28 (30
  parts), a u32 1 at byte 20 (6), `fe ff ff ff` at byte 4 with zeros at
  20 (13), and 3 others; the first declared form is the zero one on
  1,144 parts.
  Before those: the extrusions of a stream refer to the end condition's
  class by one tag (the commonest among the objects with that full layout;
  a class tag is `0x8000` with the class's index, which in a large stream
  runs past `0x0fff`: a multi-configuration part's tag `0x99ef`; never
  the end of a sketch entity's header, `ff ff 00 00 80 bf`, which once
  made a part's only cut read blind); an object
  of that tag laid out so up to its type is taken first, whatever follows
  its type (a through-all cut keeps `00 00 01 00 00 00` there, and an
  object of another class can match the full layout before it: 78
  corpus parts whose cut read as blind without a depth). A cut whose
  sketch lies in the plane of a stored planar face that surrounds the
  sketch (its points' middle inside one of the face's loops) goes into
  the material, against that face's outward normal (16 lab parts that cut
  nothing the other way, none lost); but out of a face it named itself, which
  is the material it left where it started (`runs_against`; NIST's CTC 2's
  Cut-Extrude1 cuts the pads before the base's face, mitcad#6526: taken into
  the base, it moved that face 40 mm back, and the boss Draft5 drafts reached
  past the edge the wall then had). A blind cut whose regions the stored
  bodies show emptied alike on both sides of its sketch (the replay's
  `Importer::cut_both_sides`, set where it chooses the regions) is tried
  with its distance both ways first: these keep one distance (5 turned
  tool holders cut across, mitcad#2930). An extrusion with a depth for
  each side of its sketch keeps them as `D1` and `D2`; its end condition's
  byte 2 is then 0 and the second side's type, a u32 at 20, blind
  (NIST's FTC 6 and CTC 2). Its other second sides, its drafts, a start
  off its sketch and a direction of its own are read too ([below](#what-the-history-reads-since-mitcad6526)). A cut
  up to a planar face parallel to its sketch is tested for the regions it
  emptied down to that face, as a blind cut is down to its depth (four
  processor bars' slot cut up to an earlier rebate's floor took every
  region near its walls before, mitcad#2930). A cut longer than 20 mm is
  sampled at sixteen depths across its reach, and where the material test
  tells nothing on either side its walls' regions are taken (a block's
  long cut of two concentric circles took a counterbore's ring that lay
  between four sampled depths, mitcad#2930). Where the walls do not decide
  alone, a region no wall of the cut lies in that a later cut reaches is
  left to that cut (four harvester bars' slot cut took the slot's other
  half, which the next cut makes shallower, mitcad#2930). Regions a later
  cut reaches as deep as they were emptied leave the walls to decide also
  where a hole or a pattern that may empty material anywhere comes after,
  as long as it comes after that later cut too (what follows the later cut
  cannot tell whether this one took the region): three slots of one
  sketch, cut one each at 2, 2.1 and 2.1 mm with a pattern of holes after
  them, were each cut with all three before, and the last cut, finding
  nothing new, deepened the first slot by 0.1 mm (five bars, mitcad#2930).
  A hole between them keeps the region with this cut: it may sit on the
  wall this cut made there (two knife parts). A region of the loop with
  no material before the cut (beyond the body, or taken by an earlier
  cut) does not keep the walls from deciding either, unless a later
  pattern copies the cut (three bars whose slot cuts' loop also held the
  area beside the body, each cut taking all three slots, mitcad#2930). A region no wall of the cut
  lies in that the stored bodies empty only in part, every emptied point
  of which a later circular pattern's copy of the cut explains (turned
  back about the pattern's axis by one of its copies' angles, it lies in
  a region the cut empties whole), is left to the copies (four sprockets'
  tooth gap cut took the ring of teeth around it, which the copies empty
  at the other gaps only, and cut the teeth away, mitcad#2930;
  `LaterRemovals::copies`). Type 4 (up to a surface): the face
  the first face record after the end condition names, found among the
  stored faces by its id (`history::faces`) and given to the replay by a
  point inside it and its plane; where no final face has the id, among the
  faces of the imported bodies the history starts from (a face a later
  feature covered; `StoredFaces::imported_faces`, mitcad#2930; a B-spline
  face there still has no point read). Type 3 (up to a vertex): a
  sketch's point (`moPointRef_w`: the sketch's feature id, its stamp, the
  point's class tag and its number among the sketch's points, then
  `ff ff ff ff` and a u32 0, as the sketch's lines name their ends;
  `sketch_point_ref`) comes in up to that point of the decoded sketch; a
  vertex of the bodies (`moVertexRef_c`, `moEndPointRef_w`) names the
  faces around it in a face record, and is the one point the stored
  faces it names share (`faces::vertex_named`), else the point some
  records keep after the face record (`58 1b 00 00`, x, y, z and 1.0;
  `faces::vertex_kept`), which the replay finds as a vertex by its place
  (mitcad#2930: four of seven extrusions up to a vertex read; the others
  name faces the stored bodies do not keep). Type 7 (up to a body) is not
  translated yet: its record does not name the body plainly (two jigs,
  each deleting a body after it). The profile is the sketch's area: one loop of every
  curve that is not construction geometry, whose even-odd regions the
  replay selects (`_f3d_profile_loops`). Where a curve ends inside
  another (a slot's sides ending on a keyway's top line), those regions
  need not be the file's: the item asks the replay to keep the ones the
  stored bodies fill on the extrusion's side
  (`_profile_by_stored_bodies`, `filled_set` in
  `core/import-replay`; its points over each region at every depth are
  read along one line through each point and the bodies, their
  crossings found at once, `inside_both_ways`, and classified where the
  lines leave them in doubt, a line along a wall's face told by
  four beside it: classifying each point cost
  about a millisecond a point, most of the replay's time on parts with
  many regions or many faces, mitcad#2929. One line tells both sides of
  the sketch, and the second set of bodies is crossed only at the points
  the first gives material at: the bodies before a cut where it emptied
  material, the stored bodies where an addition's is new. A stored face
  holding every outline of a sketch of a thousand curves is a
  classification against all of them at each crossing; a segment each way
  crossed it twice at every point, and a cut's choice over a stored body of
  1044 faces took 12 to 35 s, mitcad#4970. A face is crossed only where the
  line passes through its box: an oblique line's own box is the body's,
  and every face of a body of large spline faces was intersected with
  it. Where a line meets a plane face away from its boundary, the face's
  boundary pieces kept with it tell inside or outside, and the face's
  intersector is not asked: on the floor the earlier cut of the sketch
  left in the replay (hundreds of holes, wires through a vertex twice)
  the intersector classified every point against every edge, and one
  body's crossings in the third cut's region check over the 1044-face
  design took 133 to 143 s, so the item's time ran out before its
  definitions were evaluated, mitcad#5048; the bodies are crossed one
  by one only until the item's time is over); the file's own chosen contours
  (`moContourChooser_c`) are read for a later use of a shared sketch only
  (below). 12 of 22 such sprocket
  parts replay whole with it. So does an extrusion whose sketch another
  feature uses too (an instance node `Sketch2<3>` names it), each taking
  some of its regions: a through cut and a shallower pocket of one
  sketch. The extrusion's instance node lies among the nodes before the
  next tree item (it is no item of its own) and names the sketch, which
  need not be the last one read (three cuts of one sketch after four
  sketches). Every extrusion asks for it now (where the loop's regions
  are no exact selection): a cut always (a curve with an open end, a
  square whose corners cross a rim circle), an addition whose loop took
  one region among all the sketch's regions (a bar's outline split along
  its middle, of which the loop takes one half), one whose loop took more
  only where a curve ends inside another or the sketch is shared
  (`_profile_join_by_stored_bodies`: a region a later cut takes through
  shows no material in the stored bodies). An addition leaves out a
  region of its loop the stored bodies leave empty on both sides of the
  sketch where nothing after it empties material (no cut, hole, pattern
  or mirror later): kept, it stays a body the file has not (a hook whose
  loop took a circle's region too, a separate disc). An addition's area
  the face's edges cut into pieces, one left empty on both sides by the
  stored bodies and another filled, is its filled pieces where nothing
  after it empties material (`areas_with_empty_pieces`: a pad whose
  outline reached over a hole of the imported body, mitcad#2929). Regions extruded
  together whose outline runs along one spline keep that spline's side in
  one face where they meet, also at a knot where the spline's curvature
  jumps or its tangent turns by less than 1e-3 rad, as at the joints of
  a spline the reader joins from the file's pieces (the geometry's face
  join, `continues`: pieces of one sketch curve meeting at one
  parameter, their tangents within that angle, not their higher
  derivatives; a bar's spline outline crossed by an arc stayed in two
  faces where the file has one). Two curves of a sketch that meet stay two
  faces however smoothly they meet, as the file keeps them (a glyph's
  outline curves). A later use of a shared sketch keeps the regions it
  takes after its instance node (`history::contours`, mitcad#5199): a
  count of regions, each (`moOneContour_c`) a count of edges and those
  edges (`moEdgeRef_c`), each naming four segments of the sketch by their
  ids (the u32 before each entity record's number): segment 0, the
  segment before the edge along the region's boundary, the one after it,
  and its own. The region lies on the edges' left. Not every edge is
  listed (a sign's border band lists 50 of its 60, its logo pocket 45 of
  its boundary's, the last hole cut short), so a region is read as a face
  of the sketch's loops: the loop of its first edge is its outer boundary
  where that edge runs counter-clockwise round it (else the loop directly
  around it is), and the loops directly inside the outer boundary are its
  holes; the replay gets one profile per region (`_f3d_profile_loops`,
  whole curves) and takes it as the file's own choice, not by the stored
  bodies. Read where every listed edge is a whole curve (the segments
  before and after it meet its ends), every curve of those loops meets
  one other at each end, and the loops do not cross: the 1044-face sign's
  three cuts of its one sketch (a border band, a logo pocket leaving 31
  islands, 23 letters), which were each given the whole sketch before, so
  that the first cut emptied every region and the next two found nothing
  to cut.

  The list is a contour chooser (`moContourChooser_c`, mitcad#5200):
  the count of regions and the regions, then a u32 0 or 1, an object
  reference, a u32 count M of contours, M + 1, a u16 kind (1 where it
  lists contours only) and, where M is not 0, an object array
  (`suObArray`) of M contours (`moSketchChain_c`: a u16 count and that
  many u32 segment ids, a loop of whole curves, then a tail; a chooser
  can list both regions and contours, and a contour can be open). In
  newer files (NIST's FTC 7 and FTC 10, mitcad#2930) an edge ends four
  bytes later, and an entry of kind 2 that names no segment is no curve of
  the region. A
  first use keeps its chooser in its sketch's span (from the sketch's
  node to the extrusion's). Each region keeps, after its edges, one box
  object: a u32 1, the region's box centre (3 doubles, metres, model
  space) and its diagonal (a double), then a reference and 16 zero bytes
  (the box matched the region's face box within 1 % on 929 regions of
  the corpus; a band's centre lies in its hole; a box the sketch's later
  edit left stale does not: a sprocket's first tooth extrusion keeps two
  boxes that fit none of its sketch's regions). The reader reads them
  all (`contours::chooser`, `contours::taken`): the regions as faces of
  the sketch's loops where their edges read, else their boxes; contours
  as the regions they bound even-odd. Only the regions a later use lists
  whose edges read are taken (`_profile_listed` `regions`, above); the
  others (a first use's regions, contours, boxes) are kept in the item's
  detail as `_profile_listed_not_taken` and in the trace, and the
  extrusion is chosen as below (mitcad#5200). Taken, they lost 16 of
  41 corpus parts that replayed: boxes left stale, contours whose
  regions the stored bodies do not show emptied (a bar's round end's
  circle, where the stored bodies show two of its pockets cut), first
  uses' regions that the stored bodies show partly empty, and the stored
  bodies' choices they turned off (a cut emptied alike on both sides of
  its sketch, a cut up to an earlier rebate's floor). Taking them needs
  each checked against the stored bodies first, which the replay now does
  (mitcad#5499, "The regions an extrusion's file lists, checked against
  the stored bodies" below). On the corpus' about
  5,000 parts the choosers were: after the instance node 397 contour
  choosers and about 186 region choosers; in the sketch's span about 161
  contour choosers, about 969 region choosers (many name segments the
  sketch no longer has or pieces of curves), 13 empty ones and 46 the
  reader does not parse; about 2,100 first uses have none. Otherwise a
  later use of a shared sketch
  (the one its instance node names) is chosen among all the sketch's
  regions whatever its loop selects, exactly or not
  (`_profile_among_all`), and sends its loop even where the sketch's
  curves run along one another: a bar's tip block drawn on its outline,
  whose second extrusion otherwise took the outline again. So is a cut
  whose own walls (below) are on the stored bodies where its sketch's
  curves run along one another (a bar tip's rebate cut, whose sketch
  draws the tip's outline inside a rectangle: the replay's own choice
  missed the rebate's corners). A later cut of a shared sketch that
  names no stored face, where the stored faces name their features,
  changed nothing in the file (the bars' second cut of their tip sketch:
  every region of the sketch keeps its material in the stored bodies on
  either side) and comes in suppressed with its definition. Where two or
  more sketches were read since an extrusion last took one (two
  sketches before two cuts), an extrusion takes the one whose curves its
  own wall points lie beside (within half a millimetre, seen along the
  sketch's normal; `walls_over`), the last one read where none does;
  where that one is taken already (an earlier cut's walls lay over it),
  the last one no extrusion took (`untaken_sketch`, mitcad#2929).
  A cut whose own walls are on
  the stored bodies (faces named by its feature id, not those keeping its
  name after a later feature's, as a mirror's copies do, along its
  direction: a plane parallel to it, a
  cylinder about an axis along it) has a point beside each, 0.1 mm into
  the space it emptied (`faces::wall_points`, `_cut_wall_points` in mm),
  each in one of its regions. Where those regions hold every region of
  the loop the material test below gives it, they are its regions (with
  the loop's own for a cut through all), whatever a later cut emptied too
  (an air-blaster deflector's hole cut, whose plate region a later cut
  empties); where they do not (a later deeper cut took a region's walls
  over, walls of extruded splines are not read), the material test
  stands. The walls narrow the material test's regions only where a
  later item may empty material (anything but sketches, construction
  geometry, fillets, chamfers and additions); with none, the regions the
  material test gives join the walls' (a bar end's face between two
  notches, whose walls the file no longer has as both sides are empty,
  otherwise stayed as a body of its own). Where the later items are cuts
  whose walls are read, a region the material test gives joins them
  unless one of those cuts has a wall point in it (seen along this cut)
  and reaches, by its one-side distance (or without one), across the
  depths over which the region was emptied: a tip part's rebate cut of
  3.4 mm does not empty a region through its 10 mm bar, so that region,
  bounded by the bar's outline and not by the cut's walls, is the cut's
  (`may_remove_after`, `LaterRemovals` in `core/import-replay`). A
  hole, pattern, mirror or unknown item after it keeps the walls'
  regions alone. An emptied region bounded by the very curves of a
  walled one (the other half of a hole's circle that the outline
  crosses) goes with it. A cut through all keeps the loop's regions only
  where the stored bodies do not keep such a region whole, no wall point
  lying in it, or a later item may add material (a later hole adds
  none): bar tips' through cut of two holes took the outline's region
  with them. The walls' regions also stand where the loop's other
  regions the material test gives are each reached so by a later cut (a
  bar's later cut through regions of an earlier cut's sketch it lies
  over: the material test took them for the earlier cut's). On a sketch
  on a face, an area of the sketch's own curves is one region whatever
  the face's edges cross it (mitcad#2197, as the user's sketches keep
  it); the choice by the stored bodies also offers the pieces the face's
  edges cut out of such an area (the sketch's `earlier` pieces, which a
  profile reference still resolves to), so an imported cut keeps the
  file's region closed by the face's edge where it does not take the
  whole area: a bar end's trim, an arc ending on the bar's end edge, cut
  the sliver between them, where the whole area reached past it
  (`with_face_pieces` in `core/import-replay`). A piece of an area that is
  taken whole goes with the area (offering the pieces in the areas' place
  lost 38 parts: sprockets, locking collars, chainsaw bar tips). An addition that first uses a sketch later
  features use too is chosen among all its regions, as later uses are.
  So is an addition whose sketch's curves cross (`thin::closed_curves_cross`:
  a rectangle across a circle): the file extrudes the regions it selected
  among the overlapping contours, which the loop's even-odd ones need not
  be (a block extruded as the rectangle's part inside the circle, the
  even-odd rule giving the rest of both, so that its holes cut nothing).
  So is an addition whose sketch draws a contour partly on another (its
  curves run along one another, `thin::curves_run_along`), which names no
  loop of its own: the replay's own choice took the outline alone where
  the file also extrudes a region drawn on it (mitcad#2930: a hammer's
  head block, 48000 mm3 short; six parts in all).
  An addition (an extrusion or a revolution) that took no body made one of
  its own (its "merge result" off, or it touched none): its two lists of
  bodies say so (`history::bodies`, mitcad#6526, below; NIST's FTC 6: a ball
  turned above the plate, which the next extrusion, a rod from the plate up
  to the ball, took with the plate and joins). Where they are not read, so
  did one whose faces all lie on stored bodies holding no face of
  the additions before it, while some stored body holds theirs (`own_body`;
  a sprocket's jaws, a welder frame's second body). Any other addition joins
  the bodies before it where it touches one, else it too is a body of its
  own until a later addition touches both; the replay sees which
  (`_join_or_new_body`). A pattern of a new-body
  extrusion with a cut, whose cut's copies keep to the bodies the cut
  changed, cuts each copy of the body too (the model's patterns,
  mitcad#2930: a split bearing's halves).
  A region set whose side of the sketch the material test sees clearly
  (more evidence there than on the other side) goes that way: an extent
  the other way is turned round (`RegionSet::side`). A cut within the
  import's tolerance whose tool runs along a round face's seam, which OCCT
  builds invalid, is made again on the body with that face's seam turned
  opposite the tool, for faces bounded by lines and circles
  (`seams_moved_from` in `geometry/src/boolean.cpp`): two 8 mm bars'
  pocket cut failed so and the replay took two wrong pockets instead
  (mitcad#2930).
  An addition whose loop took two or more regions also takes the regions
  outside its loop that the stored bodies fill, where no later item adds
  material (their material can come from it alone); its loop's own
  regions stay as they were (a plate whose loop took a hole for material
  and left two lobes out). A later pattern of cuts and holes adds no
  material.
  It keeps, among all the
  sketch's regions, those it emptied: at a 9 × 9 grid of points over each
  region and depths near the sketch (a deep cut through a thin bar),
  four across the cut's distance and one just above its floor (where a
  shallower pocket of the sketch keeps material), some
  have material before the cut and fewer than half of those keep material
  in the stored bodies (a later blend adds some along its walls; a region
  the cut left, or a shallower pocket's below its floor, keeps it at
  nearly every point; a region may reach beyond the body). A grid point
  within 0.1 µm of the region's outline is left out: the bodies' faces
  along the region's edges pass through it, and a point on a face counts
  as outside the body (a sprocket's 0.14 mm sliver between a tooth flank
  and a circle, whose box's diagonal is the flank, read as emptied, and
  the cut dented every flank). It also keeps
  the loop's regions that had no material before it (a hole drilled
  earlier: a pattern's copies of the cut need them), and a cut through all
  keeps every region of the loop (three jig parts' through cut, whose
  stored bodies show material under a region the file's result cut).
  A cut whose loop selects no region of the replay's sketch (an arc that
  the edges of the face it lies on close, a bar tip's rounded end) is
  chosen the same way among all the regions, none of them the loop's
  (the replay's own first choice took the face's larger region, the whole
  bar). 37 of 77 parts whose fillet's edges were missing in the replay replay
  whole with it, and 17 more of a set of 52 after the instance fix.
- **A revolution's axis**: a line handle in its span (a class tag, the
  line's place among the sketch's line records from 0, `ff×4`, `00×4`).
  Where none is found there, the line of its sketch that lies on the
  axis the stored cylinders and cones its own feature made all share
  (within 0.01 mm; six revolutions whose axis, a line of their sketch,
  the span names otherwise).
- **A revolution's angle** is its first dimension `D1`; where cosmetic
  threads of its faces follow it, their dimensions come first and its
  angle is the first angle parameter (`moAngleParameter_c`) after them.
  A cosmetic thread whose class stays unresolved is known by its default
  name (`Cosmetic Thread<n>`) and changes no body.
- **A revolution's end condition** (`moRevEndSpec_c`, the first object
  in its span laid out as its class tag or declaration, u32 1, 8 zero
  bytes, a u16 type, 14 zero bytes, a double): type 0 turns one way, 6
  is mid-plane (the angle split evenly on both sides of the sketch's
  plane); the replay takes it as the extent's `isSymmetric`, its angle
  then half the file's (each side's, as the replay's symmetric revolve
  takes it). Other types
  are left to the replay's candidates. A one-way turn short of a full one
  that adds material takes its sense from its start face (mitcad#5444):
  the stored planar face in the sketch's plane its own feature made (else,
  where none keeps its name, every stored planar face there) faces away
  from the material, so one facing along the sketch's normal is a turn
  against the normal and its angle goes to the dump negated (the dump's
  positive angle turns the profile towards the normal); faces of both ways
  (a half turn) leave it to the replay *(the private corpus: a cylinder
  revolved 359.5 degrees whose gap lay on the other side of the sketch's
  plane in the replay)*.
- **A revolution's regions**: which of its sketch's regions it turns is
  not read. A full turn that makes or adds material takes the regions the
  stored bodies fill: a quarter of each region's points, turned about the
  axis to any of four angles, lie in the final bodies, where no later
  item adds material and no history state settles it (the replay's
  `Importer::revolved_set`; 12 parts, among them tool holders whose ring
  is drawn as a rectangle on the outline's edge, a region of its own,
  mitcad#2930). A full turn that cuts takes the regions it emptied: fewer
  than half of the turned points with material before it keep it in the
  final bodies (NIST's FTC 6: a half circle on a face, cut as half a ball,
  where the replay took the rest of the face).
- **Sketch texts** (`moDimText_c`, `history::text`): the record keeps
  the string (length-prefixed UTF-16), a character format
  (`utCharFormat_c`: the font's name and the capitals' height, metres)
  where it has one, the doubles `[width, height, 0, 1.0]`, then the
  outlines: a u32 count of contours, pieces per contour, a kind per piece
  (1 a line, 2 a curve), points per piece (2, or an odd count), the
  points as `x, y, 0` (offsets from the character's pen in the sketch's
  axes, whichever way the text runs), then a u32 (0 or
  1), a flag, the count of characters, each one's pen `x, y, 0` in the
  sketch and its count of contours (a direction per character follows).
  A curve's points lie on the font's quadratic segments sampled evenly
  (every point within a micrometre of the quadratic through each five's
  first, middle and last; the 21 parts with texts), so each two intervals
  come in as a quadratic Bezier; a curve whose points all lie on the line
  from its first to its last, in order, within a micrometre (a letter's
  straight side), comes in as that line. A curve is one side face of the file's
  solids made from it: its Beziers are one edge (the glyph's `edges`),
  their joints moved onto the line of the control points beside them
  where that takes at most 0.01 mm, so that they meet tangentially (a
  part's 225 joints moved by 4 µm at most; a wrapped text's letters had
  313 side faces against the file's 88 before). The text comes into its sketch at its
  first pen along the pens' direction, with the outlines as its stored
  glyphs (advances from the pens, laid out from the pens: `penAligned`),
  so that it keeps the file's shapes where the font is not installed. A
  text without a character format is in the document's font, the one the
  part's formats (`Contents/Config-<id>`: a font's name followed by its
  height) name most; with it its outlines stand for that font where it is
  missing (a part whose text came out 0.78 mm off in a substitute font
  matches with them). The text runs along its pens (its angle theirs),
  each outline turned into that frame so that its points land where the
  file has them; a text that reads against its pens (each character's
  direction, model coordinates, after the contour counts, opposite to the
  pens in the sketch's axes: a branding iron's and a mould insert's
  lettering) is mirrored, its outlines reflected along the pens (letters
  that would overlap their neighbours otherwise stand apart). The outlines
  are the file's own layout, its widths and spacing (a wheel's text in the
  installed Arial came out half as long again, round more than its rim):
  they stand for the font where it is installed too (`glyphsAsDrawn`, the
  model's `as_drawn`). Texts whose characters do not run on one straight
  line are not read yet.
- **Wraps** (`moEmboss_c`, `history::wrap`): an emboss of the last
  sketch by the wrap's depth (`D1`), all the letters of its texts (the
  outlines that are not counters). The face and which way: the wrap's own
  faces lie at its depth from the face it wraps onto, a plane parallel to
  the sketch or a cylinder about its axis with the radius larger or
  smaller by the depth; out of the material is raised, into it sunk. A
  wrap of a sketch without texts takes its regions as the replay chooses
  them; a scribe (no depth) is not translated yet. A long text wrapped
  onto a cylinder can fail as a whole while every letter builds alone (a
  wheel's 47 letters about 308° round it: its first letter with one about
  250° on makes MitCad's wrapped emboss invalid, `geometry/src/emboss.cpp`,
  each letter a solid on the shared cylinders, fused).
- **Holes** (the hole wizard, `moHoleWzd_c`): the hole's node, then its
  placement sketch and a second sketch, then its sizes as named values:
  `Hole Dia.`/`Hole Depth`, `Tap Drill Dia.`/`Tap Drill Depth` (a tapped
  hole: its drilled hole), `C'Bore Dia.`/`C'Bore Depth` or `Near C'Sink
  Dia.`/`Near C'Sink Angle` with `Thru Hole Dia.`/`Thru Hole Depth`, and
  `Drill Angle`; a Russian part's `Диаметр сквозного отверстия` and
  `Глубина сквозного отверстия` are read as `Thru Hole Dia.` and `Thru
  Hole Depth`, and close the hole's sketches as those do (mitcad#4797: a
  Russian sheet metal part's three holes had no diameter read, and its
  second hole took the next cut's sketch). After the sizes comes the
  hole's record: its type (a u32: 200s and 210s counterbores, 220s drilled
  holes, 230s through holes, 240s and 250s tapped ones), two u32s, its
  standard, screw and size as strings, and after an empty string and a
  u32 0 the depth it was cut to at each of its points
  (`archive::hole_depths`). That depth equals the hole's size, except on
  through holes that leave by a round or an open face: their size is the
  depth where their axis meets that face, and the record's goes on to the
  far side of their rim (7 holes of CTC 2, FTC 7 and FTC 10; none of 700
  other parts). A through hole whose record goes deeper than its size comes
  in as MitCad's hole **To Next** (`{"type": "to_next"}`: through the first
  material into the space behind it), so it follows the bore it ends in
  instead of keeping the depth as a number (mitcad#6526). A
  through hole has no drill point (no `Drill Angle`; every blind one has
  it) and comes in with a flat end (FTC 10's 14 holes up to the bores
  across them had a drill point's cone left in the bore, mitcad#2930). A
  hole whose centres lie on no stored planar face (drilled
  into a cylinder from a tangent plane) starts on its sketch's plane, as a
  construction plane. A hole is drilled against its sketch's normal, or
  along it where its own cylinders on the stored bodies tell so
  (`drilled_along_normal`): their axes, which run against the drilling, are
  against the normal, and they lie on the side it points to (one of 59
  holes of NIST's models, FTC 7's second clearance hole, from the plate's
  middle plane into the wall opposite the first one's; mitcad#6526). The
  replay turns the hole where its plane faces the other way, and tries the
  other way where the first cuts nothing (mitcad#2930). The plane is
  given as offset 0 from the plane at its place: where a planar face lies
  there when the hole comes (a face a later feature took away, a block's
  top lowered by a later cut), the replay takes that face, else the plane
  as it is (mitcad#2929). A plane that touches a stored cylinder (its axis
  across the plane's normal, its radius the plane's distance from the axis
  within 0.01 mm, on the side the normal points to: holes drilled into a
  round bar from the plane on its top, `tangent_cylinder`) is given as
  tangent to that cylindrical face instead, the angle its normal makes
  with the nearest origin plane's normal across the axis; the replay finds
  the face and which origin plane and way round put the plane at its
  place (15 parts' holes into round bars, a fixed plane before). A countersink's `Head Clearance` puts it that far below
  the face under a bore of its diameter: it comes in as MitCad's
  counterdrill, the bore as deep as the clearance (13 soft jaws' screw
  holes, 10 mm deep, replay whole with it, mitcad#2930). The sizes close the hole's sketches: a sketch after them
  is the next feature's (a cut's sketch right after a hole). The first
  sketch may be a 3D sketch (`3DSketch1`), and a tapped hole's cosmetic
  threads (`Hole Thread4`, one or more) may lie between its two
  sketches. A hole on a 3D sketch keeps its centres there, its other
  sketch being its profile: the 3D sketch's point records are a sketch's
  with the kind word `0e 00` and x, y, z in model coordinates
  (`sketch::points_3d`); the placement is the plane through a point on a
  stored hole's axis, square to it, with the outward normal of the stored
  planar face there. A hole's suppression flag is not after its name (its sketches
  are there) but after its sizes: the first block `04 00 00 00 fb ff ff
  ff`, a u32 0, a u16, two zero bytes, 12 zero bytes, then a u32 1 when
  suppressed (`archive::hole_suppressed`; 1 on 4 holes of the private
  corpus's 241 parts with patterns, none named by a stored face; 0 on 164;
  a tapped hole keeps its thread object there, and its threads carry the
  flag). Which placement points are centres the file does not
  tell by any flag found: they are the points on the axis of a stored
  cylindrical face of the hole's radius (`history::design_of` reads the
  stored bodies' cylindrical and planar faces); where the stored faces
  carry their features' ids, only the cylinders the hole's own feature
  names (a plain hole of another feature, of the same diameter, is not one
  of its; a subplate's countersinks took it as one more, mitcad#2930). A hole none of whose sizes
  is the radius of a stored cylinder (no stored body placed by a
  transform) changed nothing in the file (it failed there): it comes in
  suppressed, and so does a pattern of such features none of whose copies
  is stored (a tapped hole and its circular pattern on a disk whose stored
  body has no hole, nothing suppressed; holes of two copies of a part
  that no stored face names: the replays give the stored bodies). Such a
  hole has no stored cylinder to place it by: its centres are its
  placement sketch's own points (those no curve of it uses,
  `standalone_points`), and it comes in suppressed with its definition
  (its health an error, as a fillet that failed), as does a pattern of
  such features whose definition is read (mitcad#2929). A hole suppressed
  in the file has no stored cylinder either: it is placed the same way and
  comes in suppressed with its definition, its health not an error unless
  none of its sizes is a stored cylinder's (four parts' suppressed tapped
  and countersunk holes, left out of the history before). A slot
  made with the hole wizard (`… Diameter Slot1`, `CBORE SLOT …`): MitCad's
  hole makes no slots, so it comes in as a sketch of its outline and a cut
  extrusion of it by its depth, into the face (`slot_items`). Its ends are
  a pair of stored cylinders of half its width either side of each
  placement point (the file keeps the overall length as a construction
  line through the first point, the stored ends that length less the
  width apart); a counterbored slot's counterbore is a wider outline cut
  first to its depth, and a pattern of the slot copies both cuts (a
  bracket's two counterbored slots and their pattern replay to the stored
  body). The shortest pairs come first, each stored end in one slot only
  (`slot_pairs`): a sketch point midway between two slots' far ends (the
  sketch's origin between slots at either side) pairs nothing (mitcad#2929:
  its three overlapping outlines left an island of the slot's width).
  A hole's walls on the stored bodies, and a pattern of holes' (points
  in the space their cylinders emptied, `hole_walls`, where every cylinder
  runs along the hole and each hole or copy has one), go with the item as
  `_cut_wall_points`, as a cut's do: the replay takes such a later hole as
  a cut whose walls tell where it reached, so an earlier extrusion's loop
  region the stored bodies leave empty and no later wall lies in is left
  out (mitcad#2929: a flange whose loop of three circles took its bore's
  disc, its pattern of holes drilled further out).
- **Fillets and chamfers** (`history::edges`): the file's references to
  their edges are ids into the body history, not read; the edges are
  recovered from the stored bodies: a cylindrical face of the fillet's
  radius tangent to two planar faces, or a four-sided planar face between
  two planar faces at the chamfer's distances from where they meet; the
  edge lay where the two planes meet, between the faces at the blend's
  ends (where its line meets their planes; in a chain of fillets, the
  corner where it meets the next fillet's other side plane; on a rounded
  corner, where it touches the cylinder; on a cone about an axis along
  the line, a chamfer round a bore's end that a keyway's corner runs
  into, where the cone's radius is the line's distance from the axis; at
  a face a later feature made, by the faces' feature ids, which cut the
  blend back after it was made: the nearest plane beyond the blend of an
  earlier face round that later face, else of any earlier face). Later
  means later in the history: an id tells when its feature was created,
  and a cut placed before a fillet created earlier keeps its smaller id,
  so the ids are compared by their features' places among the history's
  items (`edges::blend_edges_ordered`; by the ids themselves where a name's
  feature is not among them). A cylinder an earlier feature made ends the
  edge where its line meets or touches it, not at the corner that
  cylinder's own sides met in (mitcad#2930: NIST's CTC 1, whose pockets'
  short floor edges had no length). Where the blend face ends on another
  blend of its own feature that gives no corner so (a ball in a corner of
  three rounded edges, a toroidal blend, a rolling ball's between crossing
  cylinders, more than one face at an end), the edge ran on to that
  blend's other side: the face it is tangent to that is no side of this
  one, over a ball the side of the blends round the ball; the corner is
  where this blend's two sides and that face meet, by Newton's method from
  the blend's own end (`edges::corners`; an end's faces have to agree, and
  the faces have to carry their ids). A toroidal blend's arc and a rolling
  ball's curve get their ends the same way, and the curve is then followed
  on both sides' own surfaces from corner to corner instead of taken from
  the ball's contacts, which is off by up to a tenth of a millimetre
  between cylinders (NIST's CTC 5's Fillet1, 25 edges, FTC 8's Fillet8 and
  Fillet9, FTC 10's Fillet2). A fillet of upright inner edges and of the
  loop round their ends in one feature runs the loop's blend round the
  uprights' own: such a toroidal piece, about the axis of a cylinder of its
  own feature and of its radius (`edges::corners::round_own_blend`),
  rounded no edge of the body before and gives none, and the loop's edges
  beside it run on to the corner the upright's own sides give (NIST's
  FTC 10's Fillet1: 57 edges, 14 such pieces). A circular blend whose face borders a face a later
  feature made (a chamfer round a disc's rim, the teeth cut into it
  after) was made on the whole circle; its other pieces on that circle
  (later cuts split it, also over several bodies) are the same edge, kept
  once. A chamfer as
  deep as the wall it was made on takes the wall away whole: its planar
  strip then lies between two parallel planes facing the same way, its
  cone between two circles on them; the edge was on the higher plane,
  above the strip's edge on the lower one (the wall standing along their
  normal) or on the lower circle's radius (exact for a chamfer of the
  wall's depth; a deeper one does not fit its feature's sizes and stays
  not found). The same strip is also what a chamfer of a pocket's floor
  edge as deep as the pocket leaves (it fills the wall's foot): that
  reading, the higher face's strip edge (or circle) lowered onto the lower
  face, running with the wall on its left and its first size the rise, is
  kept beside the first, and the chamfer takes it where a line or an arc
  of a sketch read before lies over it, seen along the sketch's normal,
  and none over the first. A fillet's sides may also be
  cylinders along its axis (a rounded edge between a plane and an
  extruded arc, or two arcs) or surfaces extruded along it from a sketch
  spline or ellipse (the curve sampled and each sign change bisected; a
  curve ending on the other side, at the corner the fillet rounded, meets
  it at its end): the edge is where the sides' sections cross nearest
  the fillet. A rolling-ball blend's face (its ball's centre running
  along a spine curve, between free-form faces such as a wrapped
  letter's sides and top) rounded the edge its two contact edges (the
  face's edges at its radius from the spine, from one end of the spine
  to the other) were cut back from: at each of 64 points of the spine
  `c`, with the unit directions `a1`, `a2` to the contact edges' nearest
  points, the corner lay at `c + r (a1 + a2) / (1 + a1 · a2)`; the edge
  goes by its ends, its middle along it and its length, which the
  replay finds a curved edge by. A chamfer's planar strip ending on its own conical faces
  (the chamfer running on round an arc of the outline) ends where its
  line comes closest to the cone's axis, unless the line crosses the
  cylinder the cone meets (a square bore's side running into a round
  relief drilled at its corner, the relief's centre inside the square):
  it ended where it crosses that circle, at the crossing nearest the
  strip's end, and the circular edge's ends move there too, by at most
  twice the chamfer's distance (mitcad#2930: four sprockets' bore
  chamfers). On a circular edge where a
  cylinder meets a plane across its axis: a toroidal face of the
  fillet's radius about the cylinder's axis tangent to both, or a conical
  face about it between a circle on the plane and one on the cylinder
  (the chamfer's distances: how far their radii differ and how far the
  second lies from the plane); the edge was the circle of the cylinder's
  radius where the axis meets the plane, as far round as the blend's
  edge on the plane. A toroidal fillet between other faces about its
  axis (a turned part's shoulder between a cylinder and a cone, two
  cones, a cone and a plane): in the half plane through the axis each
  face is a line its section touches (a cone's sense read from that), and
  the edge was the circle where the two lines meet. A side may be a ball
  centred on the axis: the edge is where the other side's line meets it
  (NIST's FTC 6's Fillet2, a rod run into a ball). Its side may be
  another fillet's torus about the axis: an earlier fillet, and the edge
  was the corner it left with the other side (that side's line meeting
  its section); or a later fillet that took a shoulder away whole, and
  the shoulder was the line square to the shaft through the corner the
  fillet rolled over (where the later fillet's other side meets this
  section); or none, the fillet having taken the plane it ran into away
  whole (a groove's floor rounded into its end wall no wider than the
  fillet): that plane is the section's tangent across the axis on the
  side the face lies, and the edge the cylinder's circle there
  (mitcad#2929). A side may be a surface of revolution of a curve about
  the axis (a spun ellipse's dome): its profile is that curve, the section
  touches it, and the edge was where the other side's line crosses it,
  nearest the section (mitcad#2929). A fillet trimmed by later cuts (its rim split into arcs, its
  face cut by flats or holes) takes the faces its section touches as its
  sides and the whole circle as its edge. A chamfer's cone whose two
  edges later fillets rounded takes their other sides as its own: its
  edge where they meet, its distances from there to the cone; with one
  side rounded later and the other the face it was made on (a shaft's
  lead-in taper whose end a later fillet rounded), that face's own line
  (mitcad#2929). In place of the cylinder a chamfer's cone may meet a
  taper about the axis (a pipe thread's cone): the edge was where the
  plane meets the taper, and the chamfer's second distance the one it
  would have on a face square to the plane, by its own slope. A chamfer
  of a distance and an angle that took the face beside its edge away
  whole (a ring narrower than its run) has its distance on the cylinder
  where its cone's slope, run over rise, is the angle's tangent, on the
  plane where it is its cotangent (mitcad#2930: two threaded rings). A chamfer
  of a distance and an angle comes in as one at any angle, 45° too (on
  faces not square to each other the angle is the file's chamfer, not a
  second equal distance). A circular chamfer's edge runs with the plane's
  face on its left (seen from outside it); a distance and angle's side
  (`isFlipped`) is the face its stored distance shows: the plane where
  the edge's first distance is the chamfer's, else the other face. A
  chamfer of two distances takes its sides from the stored chamfer face:
  each of its edges, straight (between two planes) or circular (between
  a plane and a cylinder about it), comes in running with the face of the
  file's first distance on its left, with its direction, as the replay
  reads a two-distance chamfer's sides (a pocket floor's edge chamfered
  1.59 mm up its 1.6 mm wall and 4.5 mm along its floor otherwise came in
  the other way round, without the strip of wall the file keeps). A
  chamfer on a bore's mouth at the floor of a wider bore, wider than the
  ring between them, takes the ring away whole: its cone runs from the
  wider bore's wall to the narrower one's, with no plane left. Its edge
  was the narrower bore's circle where the ring was, which the stored
  faces do not hold; the import takes it from the feature's own sizes:
  the cone's slope gives its angle to the bore, the feature's distance (or
  distance and angle) its length along the bore, and the edge is the
  cone's circle on the bore moved that far towards the ring (refused when
  the chamfer would end inside the cone). A fillet whose side face a
  later fillet took away whole (the face, between it and a wall, was
  narrower than the later fillet's radius, which rolled on over the first
  fillet) has neither edge on the stored bodies: the first fillet's face
  lies between its other side and the later fillet's face (the stored ids
  tell which was made later), and the later one's between that and the
  wall. The lost face is the plane of a sketch line read before the
  fillet, extruded along the fillets' axis: tangent to the first fillet,
  meeting its other side and the wall within the line's ends, the wall's
  corner within twice the later fillet's radius of its axis; one such
  line gives both edges (without one, the edges the stored faces give
  stand). An end two fillets of half its width rounded in full (a
  plate's end, its face between the two corners taken away whole) leaves
  two quarter cylinders about one axis, of one radius, between the side
  planes two radii apart: neither counts the other as a side; the end
  face lay tangent to both where they meet, square to the way from the
  axis there, and each edge is where it met that fillet's side plane
  (they came in on the sides' tangent lines, a radius short of the
  corners). A fillet or chamfer whose edges are not found and which no
  stored face names (where the faces name their features) left nothing
  in the stored bodies (it failed in the file, or later features took
  all it made away): it comes in suppressed, as a hole that changed
  nothing does. Its records name each of its edges by the two faces it
  lies between (in fours: those faces, then the faces at the edge's ends;
  a record whose first entry its own feature names is of the faces it
  makes, `faces::edge_face_pairs`), which the stored bodies keep where it
  failed: a fillet or chamfer of one size whose every pair has its edges
  on a stored body takes those edges (`edges::edges_between`, lines and
  circles) and comes in suppressed with its definition, its timeline
  health an error (`FAILED_IN_FILE`); the replay builds it as any item
  suppressed in the file and, where it does not build here either (as it
  did not in the file), keeps its definition unbuilt
  (`Importer::failed_unbuilt`, mitcad#2929). A fillet or chamfer whose edges the replay lacks because
  an earlier item already made it is skipped and the replay goes on, where
  no history state settles it and every point the file keeps of its edges
  lies outside both the replay's bodies and the final stored bodies (the
  replay's `Importer::already_made`; mitcad#2930: six sprocket ends whose
  corner rounding, carried through a chamfer's mitre by port 3686, leaves
  the cones the file's later chamfer of the roundings' ends makes). A fillet that keeps a second value besides its radius
  (D2) is one radius where every stored fillet face its own id names has
  its first (bar tips' 1.5 mm corner fillet, its six faces all 1.5 mm);
  else it stays "of more than one radius", not translated. Where the stored faces carry their ids (the second
  number names the feature that made the face), a fillet or chamfer takes
  the edges of its own faces only, which tells blends of one size apart
  and leaves out copies a later mirror made, and a chamfer of two
  distances (`D1` and `D3`) or of a distance and an angle (`D2`, an angle
  parameter; the other distance `D1·tan` or `D1/tan` of it, the stored
  faces decide) is translated; without the ids, one size per fillet or
  chamfer. A straight edge's reference carries an `_f3d` block without a
  direction, so that the replay finds it as it finds the stream decoder's
  edges (also where the replay splits it, and traced when missing).
- **Split lines** (`history::on_faces::split_line`, `moPLine_c`,
  mitcad#2930): the faces a projected sketch split carry the split's name
  on every piece. The dump gets a `SplitFaceFeature` with a point inside
  each piece and, as its tool, the latest sketch before it along one of
  whose lines, arcs or circles every piece meets another piece. Flat faces
  only. *(NIST's CTC 2, CTC 4 and FTC 8.)*
- **Ribs** (`history::on_faces::rib`, `moRib_c`, mitcad#2930): the drawn
  curves of the sketch before it, one open chain of lines and arcs; the
  thickness between its two sides, the stored faces of its name parallel
  to the sketch, which have to lie evenly about it; the side it grew to
  against the outward normal of its faces over the chain's lines; up to
  the next faces, its ends run on to the body where those faces reach past
  the sketch's ends. *(NIST's FTC 6.)*
- **Mirrors of features** (`history::mirror`, `moMirrorPattern_c`): the
  copied features are a list of object references (a class tag, a u16
  count, u16 object indices, then the same tag with a count of 0). The
  reader does not count the archive's objects; it ties an index to a
  node by the node's own index, which an extrusion or a revolution keeps
  twice in its data (`v`, `01 00 01 00 00 00`, `v`; after its sketch on
  a copied feature), and the others (holes, fillets) by the order:
  indices grow along the stream, so the open indices between two known
  ones are the features between them, in order, when there are as many.
  Where there are more, the stored faces the mirror made tell them: a
  copy's name is the mirror's header (`kind, id, stamp, 0`), its place,
  then the copied face's header with that face's feature id
  (`mirror::copied_by_names`; six motor mounts and a support plate whose
  copied hole fell among three features of unknown index).
  The plane follows as geometry (after `c7 cf ff ff c7 cf ff ff`, a u32
  0, a u32 version: the plane's extent (largest and smallest u, then v), its origin and
  unit normal, metres); an origin plane comes in by name, any other as a
  fixed plane. Combines of bodies (`moCombineBodies_c`): after a stamp,
  the operation (a u32), eight zero bytes, then two lists, each a u32 1
  and a u16 count of u16 object indices: one object, then the bodies it
  combines (three combines of two bodies each, operation 2, the stored
  result one body). Operation 2 is a join: where its list holds as many
  bodies as the history made, it comes in as a combine of them (the first
  the target); where it holds more and an extrusion before it joined (a
  boss beside an imported body, whose lists of bodies are not read), the
  history holds its result already and it adds nothing. Newer files
  keep the operation as a u16 eight bytes earlier (`02 00 xx xx`, then
  `xx xx 01 00` and a u32 0 where older files have the operation;
  `combine_operation`): every combine of the corpus and of the owner's
  test set read as operation 0 before, each a join by its stored result
  (an impeller's hub and blades, eleven bodies, one stored body).
  Other operations are not translated yet. Where the history made another
  number of new bodies (a pattern's or a mirror's copies), the record's
  last face records name them, one each, in the list's order
  (`remove_bodies::makers_of`, mitcad#6526). All this only where the lists
  of the features before do not lead from each of its bodies to the item
  that began it (`history::bodies`). Knits of surfaces
  (`moSewRefSurface_c`): the bodies the history made so far (the base
  feature's each by its index) sewn into one, within the import's
  tolerance (`StitchFeature`, the model's `stitch`: a solid where the
  faces close up); which surfaces it takes is not read. A thicken
  (`moThicken_c`) records after its stamp two lists (one object, then its
  bodies), a u16 0, a u32 1, a u32, a u32 3, then a u32 that is 1 where
  it fills the enclosed volume (a hopper's 0.05 mm thicken of a knit,
  whose stored result is the whole volume) and 0 for a wall (the owner's
  test set's 3 mm thicken); one that fills right after a knit adds
  nothing (the knit's solid); one of a wall right after a surface offset
  makes that surface body solid by its thickness (`ThickenFeature`, the
  model's `thicken`, a new body; its side is not read). Surface offsets
  (`moOffsetRefSurface_c`): the planar faces their face records name on
  the stored bodies, moved by `D1` (0 copies them;
  `SurfaceOffsetFeature`, the model's `offset_surface`); a face of
  another surface, or one a later feature changed, leaves it untranslated
  (the owner's test set's offsets copy 76 faces of a boundary feature and
  its fillets). Splits (`moSplit_c`) by a sketch: the curve reference
  names the sketch by its feature id and stamp, eight zero bytes and a
  u32 0x65 (`sketch_curve_ref`); the bodies the history made so far are
  cut by its drawn curves (`SplitBodyFeature`); a split by a surface's
  faces is not translated yet. The hopper's
  imported bodies come in as two closed bodies (32 faces each), so its
  knit has no free edges to sew and the replay does not give its stored
  body. Mirrors of bodies (`moMirrorSolid_c`): their bodies by id
  (a u32 count and body ids), each face of them as a face record, then the
  plane reference and, where the plane is a plane of its own, its geometry
  as above. Translated as a mirror of the body the history made first
  (every later feature joined it), joined with its image. A plane given
  as a face of the body keeps only `-1, 1, 1, -1` in its block and a face
  record whose place (a cut's face) is not the sketch entity's number;
  the face itself is gone from the stored bodies (the body and its image
  join across it). Where the body mirrored is the imported one, the plane
  is the stored bodies' plane of symmetry (`mirror::mirror_faces`): half
  way between their ends along a model axis or a stored planar face's
  normal, where nine tenths of the stored vertices off it mirror onto
  stored vertices and at most half of the imported body's onto its own
  (it is not symmetric about it already); it comes in as that plane
  (marked `_sldprt_plane_by_symmetry`), not as a face: the replay's body
  need not have the face there when it mirrors, and the plane is what the
  file keeps of it. A part with several such mirrors shows
  only the last one's symmetry: the next plane is used for each, and the
  others are not translated.
- **Imported bodies** (`moBaseBody_c`): the history starts from the
  bodies the part's imported feature keeps (`Config-<id>-FeatureBodies`,
  `PartFile::imported_bodies`), as the file's base feature: the replay
  takes them as they are (`core/ffi-imports/src/sldprt_history.rs`, a state of
  their own). Where no partition keeps the part's bodies, its final
  bodies were read from those same streams
  (`PartBodies::are_imported_features_of`): the bodies already built are
  that state, not read and built a second time (mitcad#4882: the trace
  showed the stream parsed twice, the body built twice). That state is the history's only one: the features after it
  replay as in a part without an imported body (the replay's
  `Options::states_may_end`; before, each was checked against a next
  state that is not there, and every cut after an imported body was left
  out as not cutting into any body, mitcad#2930). Their choices are made
  as there too: a cut of a sketch other cuts share takes the regions the
  final stored bodies show it emptied, its walls telling which (the
  replay's `Importer::past_states`; before, every such cut took all the
  sketch's regions: bars whose slots are pocketed to a depth each by its
  own cut came in with every slot at the deepest, mitcad#2930). Once one
  of those features falls back, the ones after it have no state left to
  check a definition against: none is tried, each falls back at once
  ("not tried: an item before it fell back, and the file's history
  keeps no later state to check its result against"), and the stored
  bodies come in as before (mitcad#4919: each such feature evaluated
  definitions for its whole minute, and parts with three to six of them
  took 200 to 360 s, over the corpus's time limit under a check's
  load). A feature after the fallback to the stored bodies of a part with
  no step-by-step history continues on them where a definition leaves them
  as they are; a plain cut (sketch regions, a distance to one side) whose
  tool clearly takes material from them (points over its regions at two
  depths: at least a quarter of its volume, and far more than leaves a
  body the same) cannot, and is settled without its boolean
  (`Importer::cut_takes_material`, mitcad#4970: a cut's definitions on a
  stored body of 1044 faces took 10 to 25 s each, its whole minute,
  before it was skipped). The imported bodies first in the history, one or several
  with nothing modelled between them (the base feature keeps every
  imported feature's bodies: 12 parts with a second or a fourth replayed
  whole, mitcad#2929); one after other bodies is not translated.
- **Linear and circular patterns** (`history::pattern`, `moLPattern_c`,
  `moCirPattern_c`): every node keeps its feature id after its code, and
  the file names a face by the id of the feature that made it, a stamp
  of that feature and the face's number. A face a pattern made as a copy
  is written as the pattern's id and stamp followed, 8 bytes on, by the
  id and stamp of the feature whose face it copies: those features are
  what the pattern copies (a pattern of a pattern names both). Where its
  span keeps none, the stored bodies' faces tell: a copy's face id
  (`FACE_ID_2001`, `XtBody::face_ids`, any of a face's names) is `kind,
  pattern id, stamp, 0`, its place in the pattern (a number per
  direction), then the id of the face it copies (`kind, feature id,
  stamp, 0, place`); older saves keep the pattern's face ids in the
  stream only with the later nodes that use its faces, searched last.
  Where none of these names a feature (a pattern suppressed in the file
  made no face), its span's list of object references, as a mirror's
  (a class tag, a u16 count, the features' object indices, the tag with a
  count of 0), names them by their own indices (`listed_features`; a
  turned handle's two suppressed circular patterns and another part's four
  suppressed linear patterns of holes come in suppressed with their
  definitions, mitcad#2929).
  The counts are integer parameters (`D1`, `D2`, a u32 where a length
  keeps its double), the spacings `D3`, `D4`; a circular pattern's count
  is `D1` and its spacing the angle `D2` (`D3` is count × spacing, 2π
  for a full turn; a pattern spaced equally keeps only `D3`). Each
  direction's (or the axis's) reference object ends in a block of its
  line, `c7 cf ff ff c7 cf ff ff`, u32 0, u32 (a version), two zero
  doubles (one in older saves, a u32 0 more before them in the newest,
  version 12000), the length, the start and the unit direction. Which
  way a direction goes: a copy's face at the first place along it lies
  one spacing along or against its line from the face it copies (a
  circular pattern's, one spacing about its axis), as the stored faces
  tell; where no such pair of faces is stored, the two bytes six before
  the first reference object's class tag are the directions' reverse
  flags (a linear pattern copies along its line unless flagged, a
  circular pattern turns the negative way about its line unless flagged;
  a full turn needs neither). Whether the file moves the original's tool
  or rebuilds each copy in place is not decoded: linear patterns move it
  first and rebuild where that fails, circular ones move it (the same
  copies for the features translated). Seen on all 21 linear patterns
  and the circular one of NIST's 2018 models, each checked against the
  copies in the stored bodies. On the private corpus: the flags and
  lines agree with the spacing dimensions' witness points in all 83
  linear patterns where those lie along the line; every one of its 109
  linear and all but one of its 213 circular patterns keep a line block;
  the stored faces name the copied features of 158 of the 179 patterns
  in the parts whose patterns' own spans name none. A pattern whose
  stored copies copy one cylinder of a hole with several centres at
  every place, and another of its cylinders at none, copies those faces
  (`FacesPatternType`), not the whole hole (`pattern::copied_cylinders`;
  a hole with two centres on the private corpus, each copied by its own
  circular pattern). A circular pattern of the feature that made the
  part's first body (the first new body item, no imported body before
  it) has its copies merge into that body where they touch it, as the
  file merges every addition's (`_combine_copies`, the pattern's
  `combine`; mitcad#2929: three parts whose copies came in as separate
  bodies; a circular pattern's `combine` takes features as a path
  pattern's does). A linear pattern's `combine` is for bodies only: such a
  linear pattern (one part) is not done yet.
- **Sketch-driven patterns** (`moSketchPattern_c`, `Sketch-Pattern1`):
  the copies sit at a sketch's points, each the original moved without
  turning. Their stored faces name the copied faces as a linear
  pattern's do, with the copy's place (1, 2, …); each place's move is the
  one most of the faces copied there share (`pattern::at_points`). They
  come in as `PointPatternFeature` (the copied features, an anchor on the
  original and the points it goes to), which the import makes MitCad's
  `pattern_at_points` at those points, fixed: the driving sketch and the
  reference point the file keeps are not read (two parts of the private
  corpus).
- **Face references** (`history::faces`): a feature that works on faces
  keeps a record per face, after a 16-byte marker (`7d c3 94 25 ad 49
  b2 54` twice) and two zero bytes: entries of a class tag, `00 00`, a
  second tag, a u16, the id of the feature that made the face, that
  feature's stamp and the face's place among its faces (one u32 or more,
  up to the next entry), the face itself first, then its neighbours. The
  stored bodies' faces carry the same names in their id attribute
  (`FACE_ID_2001`: kind, feature id, stamp, 0, place; the XT reader's
  `XtBody::face_ids`), so a record names its stored face exactly. A face
  a later feature made from another keeps the other's name after its own
  id; a face a later feature only trimmed keeps its name, and a face can
  carry several ids (a later feature's name beside the earlier ones). A
  record names a face made from another by an entry header nested in the
  place, then the other face's feature id, stamp and place. A file's
  first face record declares its two classes instead (`ff ff 01 00`, a
  u16 length and the name, `00 00`, the second class) and writes the
  second's object in full (its configuration's name among its bytes);
  the first face's feature id, stamp and place follow it, up to the next
  entry, which has the tags' form, and its stamp is that of a later
  entry.
- **Sheet metal** (`history::sheet`): a base flange (`moSMBaseFlange_c`)
  of a closed profile is a plate: its thickness and the side of its
  sketch plane its material lies on are read from its own planar faces
  parallel to the sketch on the stored bodies (two offsets along the
  normal: `0` and the thickness, `0` and minus it); the thickness has to
  be a value the sheet metal node before it or its own span keeps, and at
  most a fifth of the profile's smaller extent. It goes to the replay's
  sheet family as a `face` sheet item of a new body (`core/import/SCHEMA.md`,
  *Sheet metal*): MitCad's sheet rules and Face. The K-factor is the sheet
  metal node's `D2` (0.5, listed as not read, without one, mitcad#6212). The
  bend radius (the thickness) and the reliefs (round, of the thickness)
  are not read and listed so; a plate has no bend for them to shape. A base
  flange after the sheet's body is a tab, a `face` of operation join, its
  material on the side its own faces away from its sketch plane lie. The
  sheet metal folders and parameters (`moTemplateSheetMetal_c`,
  `moSheetMetal_c`, `moTemplateFlatPattern_c`, `moFlatPattern_c`) change no
  body in the folded state the stored bodies keep, as do the flat
  pattern's bends (`Flatten-<bend>`, `moUiBend_c`) and the sheet nodes of
  other configurations, known by their names where their class is not
  resolved (`Sheet-Metal<n>`, `Flat-Pattern<n>`). The flat pattern's own
  sketches (its bend lines, its bounding box: the sketches right after it,
  past its bends and its dimensions) draw on the flat state and are no
  features of the folded part (mitcad#2929).

  A base flange its bends follow (`BaseBend<n>`, `moSketchBend_c`, whether
  or not its sketch closes) is a contour (MitCad's `sheet_contour`, a
  `contour` sheet item the replay's sheet family translates,
  `core/import-sheet/src/contour.rs`). Which of the sketch's lines it runs
  along is read from its walls on the stored bodies: a drawn line carries
  one of its planar faces square to the sketch on it, and the nearest one
  beside it a thickness away (up to 20 mm); those lines joined end to end
  are the chain, the side the second walls lie on the material's side of
  travel, their distance the thickness, which has to be a value the sheet
  metal node before it or its own span keeps *(the owner's assemblies of
  7.12.2026: four channels whose sketch is a rectangle, three of its
  sides walled)*. Its width runs between its faces parallel to the
  sketch (one way, the other way or symmetric about the plane). The bends'
  inside radius is the smallest of the cylinders the bends or the flange
  name on the stored bodies (every other one of it or it and the
  thickness), a value the file keeps (a bend's or the sheet node's
  dimension: the four channels keep 3.5 mm on the sheet node and 5.5 mm,
  the outside radius, on each bend); the chain has one line more than
  bends. The K-factor is the sheet node's `D2` (a scaler parameter between
  0 and 1), else 0.5 listed as not read.

  An edge flange (`moEdgeFlange_c`) on a free end of a contour's sheet is
  read from its faces: its bend (the cylinders its bend item, `EdgeBend<n>`,
  or it names) about an axis along the sheet's width at the chain's end
  nearest it, of an inside radius the file keeps; its wall square to the
  end wall (90 degrees) with its outer surface flush with the end (the
  material inside); its length to the outer virtual sharp, from the end
  wall's surface on the bend's outside to its far end, a value the file
  keeps; and its extent along the edge between its side faces. The edge
  is the end's edge as it was when the flange was made, which an earlier
  cut may have shortened: it runs over the flange's own extent and the
  base flange's end faces still flush at the end beside it (four channels'
  flanges on an end a notch had cut 75 mm off). Where the flange runs
  along part of that edge, its widths from the edge's middle towards its
  ends are `EdgeWidth_1` and `EdgeWidth_2`. It goes to the sheet family as a `flange`
  item of the `.f3d` form: the end's edge on the surface it turns
  towards, `inside`, `outer`.

  An edge flange on a side edge of one of the contour's walls (the wall's
  edge at an end of the sheet's width; mitcad#4797, a bracket's lip along
  its top wall) is read likewise (`sheet::side_edge_flange`): its bend's
  cylinders about one axis along a line of the chain, square to the width;
  the wall is the line whose middle surface lies the inside radius and half
  the thickness from that axis, the flange turning to the axis's side of
  it; the end of the width is the one the axis is nearer. Its wall square
  to the width lies either flush with the end (`inside`, the axis inside
  radius and thickness within the end) or bent from the end itself
  (`adjacent`, the axis at the end and its outer surface inside radius and
  thickness beyond it, the sheet family's `edge` position); its length to
  the outer virtual sharp from the wall's surface away from the turn; its
  extent and widths as above. The edge is the wall's edge at the end on
  the surface the flange turns towards. The profile sketch between an
  edge flange and its bend is the flange's own, as its bend is: neither is
  an item of its own once the flange is read.

  Insert bends (`history::insert_bends`, mitcad#5444): a Flatten-Bends
  (`moFlattenBends_c`), its bends (`moOneBend_c`, `RoundBend<n>`), the
  sketch of its sharp state (`Sharp-Sketch<n>`), its Process-Bends
  (`moProcessBends_c`) and the sketch of its flat state right after it
  (`Flat-Sketch<n>`) make a body of other features sheet metal. Where the
  body is one curved wall and every bend a round one (a curved face the
  body has), the folded state is the body as it was. The wall is read from
  the stored body: its curved faces share one axis, and two of their cones
  (or cylinders) are of one slope a sheet's thickness apart, the outer one
  holding the material inside it, the inner one outside it (other curved
  faces are its ends: cones square to the wall where its ends are square to
  it); the thickness is their distance square to the surfaces, a
  value its own span (from the sheet metal node before it) or a sheet metal
  node keeps; two flat faces along the axis facing each other, each the
  same distance from it, are a rip, their distance its gap (a value the file
  keeps). It goes to the sheet family as a `convert` sheet item: MitCad's
  Convert to Sheet Metal of the wall's outer face (found by a point inside
  it), the material behind it, the face developed exactly; the K-factor is
  the sheet metal node's `D2` where read; the bend radius (the thickness)
  and the reliefs are not read and listed so, as the wall has no sharp edge
  to bend. The bends, the Process-Bends and the two sketches are the
  Flatten-Bends' own, no items of their own. Their sketches and a flat
  pattern's (`Bend-Lines<n>`, `Bounding-Box<n>`) are sketches by their
  default names where their class stays unresolved, and a flat pattern of
  an unresolved class is one by its name (`Flat-Pattern<n>`) *(the private
  corpus: two revolved cones whose insert bends' sketches stayed of an
  unknown type)*. Insert bends with a sharp bend (`SharpBend<n>`, an edge
  the bend rounds, which changes the body), on a body of several stored
  bodies or not one curved wall are not read.

  Not read yet, each with no part of the private corpus that shows it
  (17.12.2026; its seven base flanges' and four edge flanges' parts): an
  edge flange at another angle or position (the four edge flanges are read),
  a plate on both sides of its sketch (each plate read lies on one side).

  A base flange of an open profile with arcs (mitcad#5489): a drawn arc
  whose ends are ends of two walls' lines joins them in the chain, the bend
  there (`sheet::contour`). Its bend's inside radius is the arc's, less the
  thickness where the arc's centre lies on the material's side of travel
  (the chain the bend's outside); it has to be the radius the bends'
  cylinders on the stored bodies show (`sheet::bend_radius`). The chain's
  lines are one more than its bends (`BaseBend<n>`), arcs among them. The
  `contour` item lists the arc among the lines and MitCad's Contour Flange
  makes it the bend at the lines' virtual sharp, of the arc's radius
  (`core/model/src/sheet/folded/contour.rs`, mitcad#5489) *(the private
  corpus: a plate of a line, a tangent arc of 100 mm and a line, its bend
  98 mm inside, 2 mm thick)*. An edge flange on such a sheet is not read
  (its base keeps the chain's lines only, `sheet::Base::of`).

  A base flange of one line is a contour without a bend: its item takes
  the thickness for the bend radius, listed as not read. Where later
  features took its faces at both ends of its width (cuts whose outlines run
  along its sides), its width is the stored bodies' extent along the
  sketch's normal, read where that extent is a value its own span keeps
  (its parameters up to the next feature of the tree, among them a node
  named by a GUID whose `D2` is the width) *(the private corpus: a plate of
  one line 60 mm long, 2 mm thick, 32 mm wide about its sketch plane, three
  cuts shaping its outline)*. That part's sketch keeps one more arc record
  whose centre and end are points the sketch does not keep (three point
  records, the arc naming the fourth and fifth): the leftover of an arc no
  longer drawn, left out (`1 of its curves were left out: their points do
  not agree`); the stored plate is flat.

  Not read: the base flange of the corpus part with the arc above. Its
  chain, thickness and bend are read; its width is not: cuts on its flat
  state (between an Unfold and a Fold) took the faces at both ends of its
  width, the stored body's extent across the sketch plane (84 mm) is no
  value the file keeps, and which way the width the file keeps (88 mm, its
  parameter node's `D2`) runs from the sketch plane is not read from the
  file's own data (both parts' parameter nodes are byte for byte alike but
  for their values, both symmetric). Its Unfold and Fold are not translated
  either.
- **Move Face** (`moMoveFace_c`, `history::move_face`): its record says
  whether it offsets its faces along their normals, moves them along a
  direction or turns them about an axis, and names the faces; its first
  dimension keeps the two points it is measured between (three for an
  angle; 21 bytes after its value, 23 in newer files:
  `archive::measured_offset`), which give the motion itself. A face is
  named to the replay where it lay before the move: the stored face moved
  back by this move and the later ones, else the imported body's face or
  the face an earlier extrusion made *(29 moves of thirteen corpus parts and NIST's CTC 3)*.
- **Shells and drafts** (`history::dressup`): a shell's thickness is its
  first dimension and the records before it name the faces it removes;
  what is left of a removed face (the rim) keeps its id, so a point inside
  it lies on the removed face. Its side (inwards or outwards) is where a
  wall it made lies against the face it was made from. A draft's angle
  is its first dimension; its neutral plane a block after two `c7 cf ff
  ff` words, a u32 0 and a u32: after the doubles `-1, 1, 1, -1` the
  plane's point and normal; the records after the block name the drafted
  faces. A drafted face keeps its id; its stored plane leans towards the
  pull direction, which is the block's normal or its opposite (no flag
  for it was found in the stream), and the face before the draft is the
  plane through the line where it meets the neutral plane, along the pull
  direction. A face a later feature changed (renamed or turned again) is
  not translated.
- **Helices, composite curves and sweeps** (`history::curves`): a helix
  and a composite curve keep their curves in their own spans as XT
  transmits of wire bodies (`mitcad_xt::convert::edges` reads them). A
  helix becomes MitCad's fixed helix about the axis its stored curve turns
  about (found from the curve's tangents and points), its turns and sense
  the angle the curve goes round the axis, its rise the curve's from end
  to end; the stored curve has to lie on that helix within 0.01 mm. A composite curve becomes fixed curves
  (lines, arcs, splines) joined end to end. A sweep names its profile's
  sketch and then its path (a sketch, a helix or a composite curve) by the
  features' ids (`00×12 <u32 id> <u32 stamp>`); the path goes to the
  replay in MitCad's own form (`_fixed_path`).
- **Thin extrusions** (`history::thin`, `moExtruThin_c`, in some saves
  `moBossThin_c`, and `moCutThin_c`, all with the adding code; a
  `moBossThin_c` wall came in as a solid extrusion before, mitcad#2930):
  an extrusion's depth and end
  condition, the wall's thickness `D5` (a second side's `D6`, 10 mm when
  unused). The side the wall lies on was not found in the stream; of the
  profile's first curve, the stored planes or cylinders at the offsets
  each side gives (inside, outside, centred, both sides with D5 and D6)
  settle it. An open profile (one chain) has its inside as MitCad's: the
  area it encloses with its chord, or the left of its first curve when it
  is straight. Walls on both sides go to the replay as the location
  `BothSides` with `_thinExtrudeWallThicknessInside` (MitCad's `both`).
- **Moves and copies of bodies** (`history::moves`, `moMoveCopyBody_c`):
  the record keeps the transform as nine doubles of a rotation (row by
  row), an eight-byte word and a translation (metres), and names the body
  by a face record. Whether it copies the stored bodies tell: a copy
  leaves its source where it was and a congruent body where the
  transform puts it (the rows read either way), a move the body moved
  only (taken back by the inverse; where the file keeps the body's own
  placement, that settles which way the rows read). The dump's
  `MoveFeature` names the body by points on its edges before the move
  (`_f3d.edge_points`), a move's also by the item that made it
  (`_f3d.producer`: the feature of the face the record names, as later
  features can have made every edge the stored body has left, NIST's FTC
  10), its transform as a 4×4 matrix (cm), and `_copy`,
  which the replay gives MitCad's move as `copy`.
- **The design** (`history::design`): sketches with their plane,
  extrusions and revolutions on the sketch right before them, holes,
  fillets, chamfers, patterns, shells, drafts and thin extrusions; the
  other modelling features by type,
  which keep the history from being replayed (`Design::replayable`).
- **Suppressed features** (`history::archive::suppressed`): after a
  feature node's name a u32 0, its code, its id, 10 zero bytes and a u16
  count of 6-byte entries; then (4 bytes on when there is no entry) a u16
  1 marks the feature suppressed in the configuration (on the 241 corpus
  parts with patterns: 12 patterns, 5 fillets and 25 extrusions, none of
  which a stored face names, and no feature a stored face names). Their
  items come in suppressed with their definitions; a suppressed pattern
  whose definition is not read comes in as a suppressed placeholder, and
  any other suppressed feature not translated is left out of the history
  (it changes no stored body) instead of keeping it from being replayed.
  The leading u32, otherwise 0, is 1 on a feature suppressed in every
  configuration and on the sketch it consumes, with no flag after the
  id: read as suppressed too (17 corpus parts: flat patterns, and
  extrusions, cuts, a revolution, a wrap and 24 chamfers that leave no
  material or face in the stored bodies, among them an old bar's
  extrusion at the end of a tree that refilled every cut before it).
  Other values there (2, 4) are not read.

On the corpus (1 December 2026, a Python mirror of the reader): the
planes of 4,724 of the 5,974 sketches are read, 47,603 segments, 2,157
of them left out because their points do not agree; 3,636 extrusions and
353 revolutions. The ones not read yet: planes of sketches on faces kept
otherwise, splines, ellipses, slots' arcs laid out otherwise, extrusions
up to a face, a vertex or the next face and their second sides,
revolutions' axes.

Through the import (`import_sldprt`, 1 December 2026): about 329 of the
corpus's 1,512 parts hold only features it translates. Of the 140
smallest of them imported, 134 came in with their history giving the
stored bodies exactly (130 extrusions, 24 revolutions, 159 sketches in
them); 4 thin extrusions are not translated, and two parts with a
revolution and cuts fall back (a cut through the middle of the body on
an origin plane, and a revolution profile not closed). Of NIST's 11
FTC/CTC models, FTC 11 (a revolution) comes in fully parametric; the
others hold holes, fillets, chamfers, patterns, mirrors or drafts, not
translated yet.

A body counts as replayed only where its face count agrees too
(mitcad#3429). An extrusion of sketch regions that split one spline
between them (a bar's outline drawn as one spline, crossed by the lines
that divide it into regions) gave its side along the spline a face per
region, each on the extrusion of its own piece of the curve, where the
file keeps one face: the geometry's same-surface join now puts pieces
that go on from each other exactly (one direction and degree, the next
starting at the parameter and point the last ends at, the derivatives
below the degree equal there; the sketch's pieces keep the spline's
parameters) on the extrusion of the joined curve and joins them
(`geometry/src/face_join.cpp`, `on_joined_extrusion`; the test
`geometry.spline_side_join`). 25 of the 37 parts that differed by face
count only came in whole with it. Pieces of one cylinder or torus that
together do not go round but meet on the surface's seam (one piece ends
at the period, the next starts at 0: a hole's wall cut open on one side,
a revolution's torus split by a later cut) shared an edge with a curve
for each of them on the one surface, which the merge keeps as a seam;
the pieces before the widest span of the surface no piece covers are now
moved a period on, so that they meet at one parameter and are joined
(`across_the_seam`; the test `geometry.seam_side_join`; three parts).

## Mates

`mates` (mitcad#2930) reads `Contents/Config-<id>-MatesList`, part of the
object archive, by anchors (layouts in the module's documentation):

- A mate: its class declared in place (`moMateCoincident`,
  `moMateConcentric`, `moMateDistanceDim_c`, …) or a tag, the name's
  class tag, its name, eight flag bytes, its number. A mate of a tag
  takes its kind from its default name (`Coincident3`), else from
  another mate of that tag.
- Each side: its component's placement stored twice (the instance tree's
  rows), nine zero bytes (the second set on some sides of the 5000 and
  8000 files, to 3, 4, 8, 0x33 or 0x3e, of unknown meaning; such sides
  were not read before) (and a u32 in newer files), a number (the
  mate's; in the 13000 files one per side; −12345 on records without a
  placement, which belong to the mate before them), the side's number, a
  kind word and the version (5000 to 40000; the owner's assemblies of
  7.12.2026 keep 5000 in their oldest files, whose sides were not read
  before), then its geometry in the assembly's
  coordinates: four doubles, a point and a unit direction, then a plane's
  frame (a flag, the rotation when flagged, translation, scale 1.0), an
  axis's radius, or a cone's half-angle and radius (991 cone sides on the
  corpus, all with their extent's last values 1 and −1; no cylinder's
  radius is followed by a value in a radius's range); a line as `0, length, start, direction`; or an XT piece
  (a wire of one circle or line). Newer files name the side's component
  (`instance-1@assembly`, a path `a-1@top/b-1@a` inside sub-assemblies).
  Newer files also keep an axis after a run of `ff` bytes and six more
  (point, direction, radius), and some the face and line layouts at other
  byte offsets; a point is three doubles followed by the mate's end or
  three class tags and `02 00`. A mate with more records than sides takes
  the two with placements (the others keep a part where it was before);
  where none has a placement, the two that name their components, when
  each other record repeats one of their planes or axes (a face's record
  after its component's). A mate whose numbered sides are one with a
  placement and one with neither a placement nor a name, with geometry
  and the number next to the other's, takes both (the latter the
  assembly's own plane), unless it names a default plane of its
  component (then the one side, as below).
  The 13000 and 14000 files also keep records without a placement as
  −12345 three times, the kind word and the version (about 7,000 in 20
  assemblies). A side's name keeps the top assembly's name as it was when
  the mate was made (a file saved under another name keeps the old one),
  and a side with neither a placement nor a name is the assembly's own
  geometry (16 of 16 such mates hold so).
  A mate with one side whose records name it its component's default
  plane (`Front Plane@<component>`, in older templates `Front@`, `Top@`,
  `Right@`, in the oldest `Side@` for the plane across x) keeps no record
  of its other side: the assembly's own origin
  plane along the same axis (33 of 33 such coincident mates on the corpus
  lie through the assembly's origin along one of its axes).
  The side's face records ([The feature history](#the-feature-history)'s
  face references: feature id, stamp, place) name the face of the part.

On the corpus (1 December 2026, a Python mirror of the reader): 2,199
mates in 185 assemblies; every coincident mate between two planes has
its planes agree where the file places the components (853 in round 1),
and most concentric mates their axes. The sides that do not agree are
mostly records without a placement in the deep 13000-version assemblies:
their geometry as stored holds for 100 of 178 and is neither in the
component's coordinates nor in the sub-assembly's for the rest (stale or
suppressed mates, not told apart).

Through the import (`import_sldprt`, 2 December 2026, round 7, all 185
corpus assemblies with mates, sub-assemblies' own mates included): 2,795
of 4,125 mates became 1,588 joints, none moving a component. The others
are listed: mates that do not hold where the file places the components
(placement-less records in assemblies whose configurations the file
marks as needing a rebuild; neither the component's, its sub-assembly's
nor its first level's frame makes them hold), sides on components the
file suppresses, sides naming components the instance tree does not
hold, slot mates, a parallel mate alone, different parts placed alike
with faces in the same plane.

Not decoded: which mates are suppressed (the eight flag bytes do not
tell: the last is the same for every mate of most files, and none follows
the alignment, which the geometry gives), which components are fixed (no
flag found in the components' records: a byte that is 0 on the first
component and 1 on the others in 45 of 67 two-part assemblies is not
confirmed), and a slot mate's slot.

## The feature tree of parts saved in 2006 or before (mitcad#5441)

A part saved before the format kept a configuration's feature stream
(the reported part of GitHub #1734 and #1657, `_MO_VERSION_3100`, a block
with a hole saved in 2006 with Japanese default names; the corpus's one
part of `_MO_VERSION_1950`) keeps no `Contents/Config-<id>-ResolvedFeatures`
at all: its tree is inside its model stream `Contents/Config-<id>`, which
newer parts keep without it. `history::tree_stream` reads it there when
the part keeps no feature stream for any configuration (a newer part
without one for the configuration taken keeps no tree for it, as before):

- **Where it lies.** A model stream starts with the declaration of the
  part's class `moPart_c` (`archive::model_stream`). The part's header
  (its authors and its history's log, strings whose tags are not class
  references) comes first; the tree's first node is the first string whose
  tag is a reference right after a class declaration (a folder,
  `moDetailCabinet_c`), its tag the name objects' tag of the whole tree.
  The tree ends at the declaration of the part's relations (`moRelMgr_c`,
  `archive::model_tree_end`), before the part's units, views and
  materials; its last feature's span runs on over the part's visual
  properties before it. The tree keeps the lights too
  (`moAmbientLight_c`, `moDirectionLight_c`), which change no body.
- **What differs** from a feature stream, each read where it lies when the
  stream is a model stream: a sketch record's header is 13 bytes (no
  float -1.0 at its end) and its point or segment starts 29 bytes on,
  without the double 1.0 before it, a point after `04 00 00 00` and seven
  zero bytes (also the projected origin's, after the reference's objects);
  a record of colour 0 is no entity (the sketch's own head, and look-alikes
  among the objects after the records); a dimension's value lies 22 bytes
  after its name (a u32 0 more before the u16); an extrusion's start
  (`moFromEndSpec_c`) on its sketch's plane is 12 zero bytes, then the
  next object. The rest (the node codes `0x140` and `0x1ca` of extrusions
  and cuts, the end conditions, the sketch's plane, the feature ids the
  stored faces name) is as in feature streams.
- **Japanese default names**: the planes `正面`, `平面`, `右側面` (also a
  user's `平面1`), sketches `ｽｹｯﾁ`, extrusions `押し出し` and
  `ｶｯﾄ - 押し出し` take their classes by them (the reported part's second
  and third planes, later objects of the plane class, were of an unknown
  type without them).
- **Dimensions** (`history::dims`): the sketches of such a tree come in
  with their driving dimensions and the relations they need, as the
  dump's sketch dimensions and constraints. After each dimension node's
  value: a byte, a running u32, 11 zero bytes, a u32 kind (1 a distance,
  2 an angle, 15 a circle's or arc's size), the u16 2, a u16 flag, 6 bytes, then the
  measured entities as handles (a class tag, the u16 entity number, `ff ff
  ff ff`; a point by its number among the sketch's points, a line by its
  record's place among the lines from 1, a circle or arc by its place among
  the circles and arcs). Each dimension keeps two nodes alike; the one of
  flag 0 keeps the value, the other another length of it (the reported
  part: 54.3, 52.5 and 17.1 mm against its two 50 mm sides and its 20 mm
  diameter). The line handles' tag is the one the sketches' horizontal
  and vertical relations use; a distance's handle of another tag is a
  point. Relations: a u32 type, the u32 2, a u32 0, `fe ff 00 00`, then
  handles; type 4 horizontal and 5 vertical (one line), 9 coincident (two
  points). A dimension or relation is given only where the sketch's
  geometry keeps it (within 0.01 µm): two points' aligned distance (else
  along the sketch's x or y axis), a point's distance from a line, two
  parallel lines' distance, a circle's or arc's diameter or radius, two
  lines' angle (mitcad#5458, below). Dimensions of entities the sketch
  does not hold are left out. The
  dimensions of newer parts' sketches are read from their own layout:
  [Sketch dimensions of newer parts](#sketch-dimensions-of-newer-parts-mitcad5443).
- **Not read**: a part that keeps no feature stream and whose model
  stream holds no tree the reader finds is reported as `the feature tree
  of parts of this version is not read yet`
  (`history::tree_not_read_reason`), not as one that keeps no tree.

Tests: the unit tests of `archive`, `sketch` and `dims` on streams laid
out so, and the cli test `cli.sldprt_older_reported_dimension` on the
reported part (its replay to the stored body, and a side made 60 mm: the
block rebuilds).

## How it was checked

On the corpus of the ticket (2015 files: 1512 parts, 305 assemblies, 198
drawings; private, read through `MITCAD_SLDPRT_CORPUS`):

- Containers: 1350 parts, 223 assemblies and 187 drawings are compound
  files (versions 5000 to 7000), 162 parts, 82 assemblies and 11 drawings
  record containers (9000 to 17000).
- XT: every one of the 1536 partitions reads to its terminator (modeller
  versions 24 to 35; schemas 20000 to 35102 against the base 13006).
- Bodies: 1441 parts name their active configuration; 219 partitions
  hold no body, their parts' imported features do.
- Placements: the parts' stored boxes placed by the row-vector reading
  of the transforms give the assembly's stored box in 272 of 304
  assemblies (the column reading: 174).
- Contents: the box of a part's XT vertices (and ring edges' circles) in
  the configuration an assembly uses lies within the box the assembly
  stores for it for 1168 of 1214 references (885 equal within 1 µm);
  25 lie outside (parts changed after the assembly was saved), 21 hold no
  body the reader takes. The stored box holds a part's solid bodies, not
  its surface bodies: in the owner's nine assemblies three parts' sheets
  reached up to 336 mm past it, their solids within it. The import's
  report compares the box of the built solids where a part has solids,
  else of all its bodies (mitcad#2929).

The census and the study scripts are in the private notes.

Where a part's import time goes is read from its trace
(`MITCAD_IMPORT_TRACE=1`, standard error): the part's own lines (each
stored body's build, the stored bodies built, the feature history read,
replayed and kept or undone, the stored bodies taken in as they are, the
report made) carry the seconds since the import's first trace line, on the
same clock as the replay's items, definitions and region checks
(mitcad#5048), so that one trace tells the build, the replay and the
report apart. Without a trace, the part's report gives the same split on
the import's clock: `step_seconds` (`stored_bodies`, `history`, `rest`),
and the replay's `items` (each with `index`, `name`, `type`, `outcome`,
`seconds`, `evaluated_seconds`, its definitions' part of its time, and
`step_seconds`, the named steps of its translation with their times:
the translation as a whole, the region sets, the regions by the stored
bodies, the crossings of the bodies before and of the stored bodies, the
lines crossed, the points classified, the bodies measured, a cut's
material on the bodies; a step inside another counts in both,
mitcad#2930). The ctests `sldprt.corpus.*` and
`sldprt.corpus_slow.*` print it for every part of 30 s or more (`sldprt corpus: slow part <content id>: …`, each item of
1 s or more with its steps of 1 s or more), so each bundle check names a
slow part's slow step without a run of its own. A part slow in the run
before (30 s or more, or over its time limit) is imported with the trace
in the next; the test keeps it as `<content id>.trace.log` in its work
folder and prints its gaps of 2 s or more and its last line, the part's
file name replaced by `<part>`. Each stored body's entry in the report
also has `build_steps` (mitcad#4954): the builder's steps in words, as the
trace prints them (each step that ran with its seconds: built, healed,
checked, measured, boxed and the others; the build before healing split
into its curves, its surfaces with the rolling-ball blends walked for
them, and its faces' loops walked; the edges given their curves on faces
by the walk, and those healing still projects by surface kind, closed and
periodic ones apart; and for the walk and for healing, the points found
from the one before, those of them found near it without Newton (each of
which took a search of the whole surface before), and the searches of a
whole surface, both with their reason: from a knot line of a C0 surface,
after Newton failed, or a loop's start or an edge's end;
mitcad#6072). The corpus ctests print it for each body of 100
stored faces or more of a slow part (`sldprt corpus: slow part <content
id>, a body of <n> stored faces: …`).

The history's report also counts its features by kind
(`history.by_kind`, mitcad#2930): for each kind, how many came in
parametric, partial, as a fallback, skipped, or with no item of the
replay. The ctests `sldprt.corpus.*` sum them with the history's
`counts` (read, translated) over their parts (`sldprt corpus: features of
kind <kind>: …`, with the parametric ones in parts replayed whole), so
every bundle check counts the share of parametric features per kind;
the corpus's counts are the sum over its parts.

## Tests

`core.sldprt`: both containers written and read back, a damaged record
left out, blocks of many pieces with two transmits, a part's
configurations and active one, an imported part's bodies, an old save's
imploded body stream (and the data of the format's reference example),
a version-17 partition whose BODY is the base schema's, the one warning
of a stored body that does not read (mitcad#4887),
configurations without their list, the instance tree (placements, hidden, suppressed,
nested), an assembly without its tree; the corpus test (skipped without
`MITCAD_SLDPRT_CORPUS`): every file opens and every XT transmit reads.
The feature history's patterns: a linear pattern of a hole in two
directions (one reversed), circular ones partial and of a full turn,
patterns whose copied features are not found or not translated, the
copied features from face ids after the span and from the stored faces'
ids, the sense from the stored first copies over the flags, a circular
pattern spaced equally, the reverse flags before a declared reference
object, the line blocks of three versions, a pattern of one of a hole's
cylinders, a sketch after a hole's sizes, a hole's 3D sketch and the
threads between its sketches, a 3D sketch's points, a hole's suppression flag and a sketch on a
face turned in its plane, a sketch-driven pattern's points from its stored
copies, a cut up to the next face, a declared end condition with a
through-all tail, a sketch with a picture in it, a cut through all both ways
and an end condition that is not blind after a look-alike, an end
condition with a large class tag, a hole the stored bodies lack, a slot
whose ends the stored bodies lack, a slot as a cut of its outline
(synthetic streams);
`read::reading_time` reads the bodies of a corpus part of many
blends, whose exact intersections took half a minute to read (mitcad#4516;
the two others of the measurements below took minutes),
within a limit on the reading thread's processor time
(mitcad#4610; processor time since mitcad#4671: the wall time of a
loaded check slot counts its waits for a processor too), and prints both
times and the speed-up against the time before (found by content id; skipped
without `MITCAD_SLDPRT_CORPUS`). It runs as a ctest of its
own, `core.sldprt.reading_time_3` (the rest of the crate's tests in
`core.sldprt.rest`), so that every check's log shows the part's time on
its own line (mitcad#4693).
The first limits, 225 s, 225 s and 25 s of processor time, left room for a
fully loaded check, where the read itself runs about 2.3 times slower
than in a lighter one (two threads on every core, a lower clock;
mitcad#4671): 1.7 to 2.8 times the worst wall times of twelve bundle checks
after it, 112 s, 81 s and 14.2 s (most of them 55-65 s, 51-60 s and
4-5 s; mitcad#4693). After round 4 of mitcad#4693 the checks recorded
processor times of 56-69 s, 52-70 s and 3.1-7.4 s on cluster nodes (up to
88 s, 92 s and 9 s on the main host). Round 7 (a B-surface's continuation
past its ranges with exact derivatives, where the offset feet's Newton
searches had stalled) took each test to 0.5-0.8 s of the test process's
processor time in both bundle checks that ran it. The third part's limit
is now the 10x target itself, 3.8 s, so a check that passes the
test shows it read at least ten times faster than before
mitcad#4516, with room for a fully loaded node. The test also checks
that the part reads into the bodies and faces it read into before the
speed-ups (1 body of 901 faces), with no issue, so a
read cannot get faster by giving up on faces; a part not found is
ctest's skip (the line `reading time: skipped`), so a check's record says
skipped rather than passed.
The test also says where its read went, by the reader's own steps
(`mitcad_xt::profile`, mitcad#4693): every call path of the reader's
scopes (opening the file, parsing, each face, edge, surface and curve
kind, feet by surface kind, Newton searches, meetings of two surfaces,
intersections, contact lines, blend points, the body's box and check)
with its calls, its time with the steps inside and its own time, then
each step's own time summed over its paths, and what the scopes
themselves cost (one scope timed on the same machine just after, times
the scopes entered). The time line and the profile go to the process's
standard error past the test harness's capture, so every check's log of
the test (`testrun/ctest/logs/core.sldprt.reading_time_3.log`)
holds them: the hot steps of the part's read come from the
checks that run the test anyway, not from a probe run with a profiler.

The same file checks the other models' features as the file's stored
faces have them (mitcad#2930): CTC 1's Fillet1, CTC 5's (25 edges that
meet in their corners), FTC 6's Fillet2, FTC 8's Fillet8 and FTC 10's two, FTC 9's
drawing aid, the split lines of CTC 2, CTC 4 and FTC 8, FTC 6's rib and
CTC 3's Move Face; `edges::corners`' and `on_faces`' unit tests hold the
same shapes with round numbers. The ctests `sldprt.nist_<model>`
(`tools/cli/sldprt-nist-test.cmake`) import five models whole: the stored
bodies of CTC 2 and FTC 7 are valid solids, and CTC 3, FTC 6 and FTC 10
replay to theirs.

The feature history (`history::tests`, `history::edges`,
`history::mirror`): fillets and chamfers on circular edges of a shaft's
end, mirrors of features by their own indices about an origin plane and
an offset plane (and one whose copied feature is not told). On single
corpus parts (`tools/cli/sldprt-corpus-expected.txt`, checked by
`sldprt.corpus.*`): a fillet and a chamfer on circular edges
and a mirror of features whose histories give the stored bodies.

The mates (mitcad#2930): a written list read back (kinds declared, by
default name and by tag; placements; planes and axes), and the corpus
test `mates_corpus` (coincident mates' planes agree).

## Angle dimensions and parts saved before 2006 (mitcad#5458)

The sketches of a model stream's tree (the section of mitcad#5441 above)
come in with their angle dimensions too, and the trees of parts saved
before 2006 are read where they are laid out shorter.

- **Angles** (`history::dims`): a dimension node of kind 2 keeps an
  angle in radians between the two lines its two handles name. It is
  given where the lines' directions meet at its value or at its
  supplement (within 1e-8 rad, as the angles of newer parts), as the dump's
  `SketchAngularDimension` between the two lines (`lineOne`, `lineTwo`),
  driving, its parameter `D<n>@<sketch>` in radians. The file keeps no
  side for it: the replay takes the sector of the lines whose angle is
  the value (`angle_side`), so the angle drives the corner it was drawn
  at. The reported part of 2006 keeps no angle; the corpus's part of
  `_MO_VERSION_1950` keeps two, on a trapezoid (45 and 110 degrees
  between its sides and its bottom).
- **Parts saved before 2006** (the corpus's part of `_MO_VERSION_1950`,
  the only one of the test files besides the reported one of 2006 that
  keeps its tree in its model stream): before, none of its sketches'
  points or lines were read, nor any of its values. What differs from the
  part of 2006:
  - A dimension node's value lies 18 bytes after its name, as in a feature
    stream, not 22; after it three zero bytes and the running number, then
    at once (without the 8 zero bytes of 2006) the kind, the u16 2, the
    flag, 4 bytes and the handles. `archive::earlier_model_node` tells the
    layouts apart by those zeros (both runs of the 2006 layout, else the
    three zero bytes after a value 18 bytes on); a node with neither is
    read as 2006's. Its extrusions' depths (3 and 2 mm), its plane's
    offset (600 mm) and its draft's angle (10 degrees) are read so.
  - Handles are 4 bytes (the tag and the number, no `ff ff ff ff`), in
    dimensions and relations alike; a line's number is its place among
    the sketch's line records from 0 (from 1 in the part of 2006). The
    trapezoid: its sides 0 to 3, its 100 mm between lines 1 and 3, its
    angles between lines 2 and 3 and lines 3 and 0, its horizontal
    relations on lines 1 and 3.
  - A sketch record's point or segment starts 28 bytes after its header,
    after `04 00 00 00` and six zero bytes (29 and seven in 2006). Some
    points keep `05 00 00 00` there (11 of the part's 33, among them a
    point between the trapezoid's corners that no line ends at). They are
    points all the same: the lines and dimensions number their points
    among every point record, and a point left out shifts the numbers of
    the trapezoid's corners after it (read so, only its 110 degree angle
    was found).
  The part still comes in as its stored bodies: its loft is not
  translated (as in newer parts).

Tests: `history::dims::tests` (the trapezoid's angles and lengths in the
earlier layout, an angle in the 2006 layout, the short relations),
`history::archive` (a node of the earlier layout, also of a value whose
low bytes are zero), `history::sketch` (the earlier records),
`tests/read/history_older_angles.rs` on the corpus's part (its two angles
driving, with its 100 mm and 60 mm; skipped without
`MITCAD_SLDPRT_CORPUS`), and the import's
`sldprt_older_angle_5458_tests` (the angle as the reader gives it drives
the sketch: set to 60 degrees, the corner follows and the extrusion
rebuilds).

## Sketch dimensions of newer parts (mitcad#5443)

The sketches of a feature stream (`Contents/Config-<id>-ResolvedFeatures`,
compound files of versions 5000 to 7000 and the record container) come in
with their driving dimensions and the horizontal, vertical and coincident
relations they keep, as those of parts saved in 2006 or before do
(`history::dims::feature_sketch`, called from `design::design_with`):

- **The value node.** A dimension (`D1`, `D2`) is often kept by several
  nodes of one name; the one whose flag is 0 keeps its value, the others
  values the sketch's geometry does not measure (a 500 mm wide sketch's
  nodes of 1,675 and 2,756 mm beside its 800 mm one). After the value: a
  u32 kind, a u16 schema (2 or 3) and the u16 flag, 29 bytes after the
  value in a compound file's stream and 31 in the record container's;
  the handles 43 bytes after the value in both (a class tag, the u16
  entity number, `ff ff ff ff`, and in newer saves a u32 0 after each).
  Kinds: 1 a distance, 2 an angle (radians), 3 a radius, 15 a diameter, 41
  a diameter across a revolution's axis (twice the distance from the axis
  line); 47 and 16 offsets (see [Offsets, distances to a circle's rim and
  driven dimensions](#offsets-distances-to-a-circles-rim-and-driven-dimensions-mitcad5462)).
  Nodes laid out otherwise (a tolerance's
  `moDimTolerance_c` after the value) are left out.
- **Handle classes** (`dims::tags`, once per stream): the line handles'
  tag is the commonest of the horizontal and vertical relations; the
  circle handles' the commonest of the radii and diameters; failing those,
  and for the points, the handles of the first dimension of each class,
  whose class (`sgLLDist`, `sgAnglDim`, `sgPntPntDist`, `sgPntPntHorDist`,
  `sgPntPntVertDist`, `sgPntLineDist`, `sgCircleDim`) is declared right
  before its node; the points' tag else from the coincident relations of
  two handles of one tag. A handle of another tag (an ellipse, a spline,
  an edge of the body) leaves its dimension out.
- **Numbers.** A point's number is its place among the sketch's points. A
  line's is its record's place among the sketch's line records from 0,
  and a circle's or arc's among its circle records, counting the sketch's
  helper segment and the records the reader does not take as curves: a
  line projected from a model edge or another sketch (its segment after
  the reference's objects and the reference's name)
  (`Sketch::line_places`, `Sketch::round_places`; the reader's
  `line_ids`, which features use, skip them). A dimension on such a
  record is left out: the sketch does not hold its curve. Lines projected
  from the tree's planes and axes are read
  ([Projected plane lines and construction circles](#projected-plane-lines-and-construction-circles-mitcad5448)).
- **Measured.** A dimension is given only where the sketch's geometry
  measures its value within 0.01 µm (angles within 1e-8 rad): two points'
  distance (aligned, else along the sketch's x or y axis), a point's
  distance from a line, two parallel lines' distance, a circle or arc in a
  distance by its centre, a radius or diameter, an angle as one of the two
  angles the lines make (the replay takes it on the side where it is the
  value), a diameter across an axis (the construction line of two lines,
  else the second, as the axis). A dimension kept twice is given once.
- **Relations** as in the older layout (type 4 horizontal, 5 vertical, 9
  coincident on two points), their handles told and numbered as above,
  and type 9 on a point and a line as the point coincident with the line
  where it lies on it and is not one of its ends. In the record container
  (parts saved since 2015) the zero before `fe ff 00 00` is a u16, not a
  u32, so the handles start 14 bytes into the record, not 16: the GitHub
  #1529 part's base flange sketch keeps its feet and top horizontal and
  its walls vertical so, and without them its walls tilted when its tab
  was made longer.

How it was checked (a study script over the streams, not kept): on the
first 250 compound parts of the private corpus the line handles' tag is
told in 225, the points' in 218 and the circles' in all 143 that dimension
one. Of their value nodes whose handles are told, 3,083 distances between
two points, 479 between two lines, 347 between a point and a line, 462
radii and diameters, 168 diameters across an axis and 26 angles measure
their value so; numbered as `line_ids`, only 396 of the 479 did. All 1,088
relations of type 4 on a line read are horizontal, all 1,674 of type 5
vertical, all 1,270 of type 9 on two points read at one place. The rest
are dimensions to lines the reader does not hold (the projected axes) or
of handles not told. On NIST's public test model CTC 2 the lines to the
projected axes take the places 0 and 3 of its first sketch's line
records.

Tests: the unit tests of `dims` (a feature stream's dimensions in both
layouts, its handle classes, its relations) and of `sketch` (the records
not read take their places), and the cli test
`cli.sldprt_feature_dimension_reported` on the reporter's part of GitHub
#1529: its base flange's sketch carries its two distances between lines
and its tab's length, and the tab made longer, the bracket rebuilds.

## Projected plane lines and construction circles (mitcad#5448)

Two kinds of a feature stream's sketch records that the reader counted
among the line and circle records but did not read as curves now come in
as curves, and the dimensions and relations on them through
`dims::feature_sketch` as on any other curve:

- **A line projected from a plane or an axis** (the origin's axes as a
  sketch shows them). The record keeps the reference's objects, then the
  reference's name as the tree names it (`ff fe ff`, a u8 count, UTF-16),
  `04 00 00 00` and seven zero bytes, the double 1.0, in newer files 8
  zero bytes, and the segment between two points the sketch keeps as
  points of their own (`sketch::projected`). Where the name is that of a
  plane or an axis of the tree (`archive::plane_or_axis`: its class
  `moRefPlane_c` or `moRefAxis_c`, or its default name where the class
  stays unresolved, as in CTC 2, whose stream refers to the plane class
  without declaring it; `sketch::read_with`, given the names by
  `design::design_with`), the line
  is a construction line marked `Sketch::projected`; the dump gives it
  `isConstruction` and `isReference` (a reference curve, which the replay
  keeps fixed where the plane is). It takes its place among the line
  records (`Sketch::line_places`), not among the lines features name by
  number (`Sketch::line_ids`). A revolution whose axis is found by the
  stored faces (`axis_by_stored_faces`) takes the sketch's own line on
  the axis first, the projected one only where none lies there, and the
  projected line stays construction geometry. Lines projected from model
  edges (`Edge<n>`), faces and other sketches' curves (`Line<n>@<sketch>`)
  stay not read: they can bound profiles, and reading them is a change of
  its own.
- **A construction circle about its seam at the sketch's first point.**
  Its record keeps the 1.0 31 bytes on as the others do (with `0c` 20
  bytes on, bit 3 marking construction geometry), but its segment follows
  the 1.0 right away; its points 0 and 0 and its u32 0 are 8 zero bytes,
  which the reader took for the 8 zero bytes newer files keep before a
  segment, so the segment was looked for 8 bytes too far. Where no
  segment is there, the reader now takes it right after the 1.0
  (`sketch::entity_in`): the two never both fit, as a segment 8 bytes on
  would need a u32 0 or 1 where the -1.0 is.

How it was checked (a study script over the streams, not kept): on the
first 400 parts of the private corpus (compound and record container) and
NIST's 11 models, the records the reader left not read whose segment it
found: 58 lines projected from planes (the default names in English and
users' names), 2 from reference axes, some 1,440 lines and arcs projected
from model edges, faces and other sketches, and one construction circle
about the first point (no record keeps its 1.0 32 bytes on). On NIST's
public test model CTC 2 the first sketch's lines from its right and top
planes run between (0, -55) and (0, 55) mm and between (55, 0) and
(-55, 0) mm, and its side walls lie 250 and 175 mm from the vertical one.

Tests: the unit tests of `sketch` (the construction circle read, a
plane's projected line read with the plane among the references and not
read without it, a projected record's reference name), and the ctest
`sldprt.nist_ctc_02` (every item parametric; skipped
without the NIST models).

## The regions an extrusion's file lists, checked against the stored bodies (mitcad#5499)

A later use of a shared sketch whose chooser lists regions that read as
faces of the sketch's loops takes them as they are (mitcad#5199). Every
other list the reader reads (`contours::taken`) now goes to the replay
to be taken where the stored bodies agree with it, instead of being kept
for the counts only (mitcad#5200): a first use's regions and contours,
a later use's contours (the chains of 397 choosers after an instance
node in the corpus), regions read by a point inside each, and regions
read by their boxes. The item's detail keeps it as
`_profile_listed_check` (`kind`: `regions`, `contours`, `points`,
`boxes` or, since mitcad#7117, `points_and_boxes`; `value`: the decoded
loops, the points in sketch cm, or the boxes in the part's cm; both of a
region an edge of the face under the sketch closes too, mitcad#7130), beside
the choice by the stored bodies it had
before (`_profile_by_stored_bodies`, `_profile_among_all`), which stays
for where the list does not agree.

- **Regions whose edges are pieces of curves** (`contours::region_points`):
  an edge is the piece of its curve between where the curve before it and
  the one after it meet it (crossing it, or ending on it), with no other
  curve meeting it between them; the pair must tell the piece and the way
  it runs alone (a line across a circle that names the circle before and
  after it does not: the region may lie on either side, and the next
  edge is tried). The region lies on the piece's left, and its point is
  beside the piece's middle, halfway to the nearest curve that side. A
  region none of whose edges tells its piece, or one whose edge names a
  segment the sketch no longer has, is read by its box as before.
- **Boxes**: each box is the region whose box (its outline's box in the
  part's space) has its centre and its diagonal within 2 % of the file's
  diagonal and 0.05 mm (the centre within the sketch's plane since
  mitcad#5733, below); a box that fits no region (left stale by a later
  edit of the sketch: a sprocket's first tooth extrusion keeps two) is not
  used, and a list none of whose boxes fits is no list.
- **The check** (the replay's `features/listed_regions.rs`,
  `Importer::listed_set`): the regions the list names are found among the
  sketch's regions (the loops mapped exactly, as the decoded loops are;
  the region holding each point; the region each box fits). Every region
  of the sketch is then tested at the points and depths the choice by the
  stored bodies uses, on both sides of the sketch, the side with more
  regions changed being the extrusion's. An addition's listed region must
  hold new material (the stored bodies' material where there was none
  before it) at a quarter of its points, unless an item after it may have
  emptied it: a later cut of the same sketch that lists that region
  (`_profile_listed`), a wall of a later cut or hole in it, an item whose
  reach is not told (no walls, no list), or new material beneath the
  deepest later cut at a quarter of its points where every later cut's
  reach is told (the sign's logo pieces and a letter, whose later cuts'
  lists do not read onto those regions of the sketch as it is now); a
  region it does not list must not hold new material. A cut's listed region must be emptied (fewer
  than half of its points with material before it keep material) or have
  had no material before it; a region it does not list must not be
  emptied, unless an item after it may have emptied it. A later addition
  that takes regions of the same sketch as its file lists them accounts for
  the new material in those, where this one's list reads by its edges too
  (NIST's FTC 10: two bosses of one sketch, 8 mm and 4 mm high, each
  listing its own outline; mitcad#2930). Any other later addition
  excuses no region: the stored bodies do not tell its material from this
  item's, nor from what a stale list or a point that picked one piece of
  a region leaves out (three corpus parts whose first
  extrusion took one region by a point or a box, a later extrusion or
  pattern hiding the rest, replayed to another body). Where
  every region agrees, the list is the extrusion's first set, exact (read
  as the file's choice; the item's note says "the regions the file
  lists"), its extent going the way the file reads it, as the decoded
  loops' set does (one part's boss on an imported body, turned to the
  side its new material showed on, replayed to another body), a cut tried
  both ways where both sides were emptied alike; the choice by the stored bodies is
  not made. An addition's listed region that the edges of the face its
  sketch lies on cut into pieces, one of them empty in the stored bodies on
  both sides and another holding their material, where nothing after it
  empties material, is taken as its filled pieces, as the choice by the
  stored bodies takes them (that part's boss: its listed region reached
  over the imported body's slot, whose piece the stored body leaves
  empty); the set is then not exact. Where one does not, the trace names it (`MITCAD_IMPORT_TRACE`:
  "the regions the file lists are not taken", the region's area and at how
  many of its points), and the extrusion is chosen by the stored bodies as
  before.
- **A list that grew** (mitcad#2930): a first use's span often keeps
  several lists, the last holding the first's regions and more (FTC 10's
  Cut-Extrude2, whose two slots only the last names; of 397 first uses with
  a list of regions in a sample of 482 of the private corpus' parts 101 keep
  one list, in 231 the last holds the first, in 64 neither holds the other
  and in one both are the same).
  The check reads the first; where the stored bodies agree with it, which
  they can when a later hole may have emptied the rest, the last
  (`contours::last_list`, `_profile_listed_fuller`) is checked too and taken
  where they agree with it as well. A last list of other regions
  (`_profile_listed_last`, mitcad#6526) is checked, and taken where the
  stored bodies agree with it, only where they do not agree with the first.
  The first lists that sample counted were mostly entries of the sketch's own
  table of regions, which are no longer read as lists (mitcad#6490, FTC 10's
  too).

**The 1044-face sign** (three contents): the plate's extrusion is a first
use of the sketch its three cuts share, and lists one contour, an outline
of five curves of its own (none of them a curve of the border band's
loops). Before, the plate was
chosen among all the sketch's regions by the stored bodies: the band, the
logo and the letters, which the later cuts empty 10 mm deep, hold no
material at the depths an addition is tested at, so the plate came in as
40 separate bodies (128,276,000 mm3 against the stored 170,412,944 mm3),
and the logo's cut then cut into none of them (a fallback; the letters'
cut skipped). Now the outline is checked: the regions holding no
material are each listed by one of the later cuts of the sketch, and none
other has new material, so the plate takes the whole outline, and the
three cuts take their regions out of it. The first run of the check
found the plate taking the whole outline
(68 of the sketch's 68 regions, the three without material at the tested
depths holding new material beneath the 10 mm cuts) and the three cuts
their listed loops, yet the final body still differing from the stored
one. The trace's measures after each item (`MITCAD_IMPORT_TRACE_LACK`, which
the test sets on a failure) named it: the plate (173,041,722 mm3, 7 faces)
and the first two cuts (each a 10 mm cut of its one listed region, 89,990.6
and 35,459.8 mm2) lack none of the stored material; the letters' cut, the
last item, ends 351,450 mm3 (0.21 %) above the stored body with 913 faces
of its 1044: the three regions the plate's check found emptied beneath the
cuts (2,375.8, 12,601.1 and 20,168.1 mm2, together 35,145.0 mm2, 10 mm
deep) are selected by none of the three cuts' listed loops. A later use's
cut taken as the file lists it, after which nothing empties or adds
material, now goes through the same check, and the regions of its sketch
it does not list that the stored bodies show emptied (with material before
it, so nothing else can have emptied them) are added to it by the stored
bodies; the set is then not exact and its note says "the regions the file
lists and those the stored bodies show it emptied". Which of the three
cuts the file meant them for is not read (the listed loops select none of
them); all three cut 10 mm from the same sketch, so the final body does not
tell.

**Census.** The reader's corpus test (`history_corpus`, the ctests
`sldprt.corpus_reads.*`) counts the lists sent to the replay by kind
("listed regions the replay checks", "listed contours the replay checks",
"listed regions by points the replay checks", "listed region boxes the
replay checks") beside the extrusions choosing among all the sketch's
regions; an import of the corpus counts the extrusions whose note says
"the regions the file lists" against those chosen by the stored bodies.
The import's count of a whole check (bundle-dev-1142, the mitcad#5769
code: the 24 `listed-census*.txt` files its `sldprt.corpus.*` shards
wrote on 2026-12-20, 07:21 to 07:29 UTC, summed): 1338 extrusions whose
file lists their regions, 487 (36.4 %) taking them as listed, 0 taking
them with the regions the stored bodies show they emptied, and 851
(63.6 %) chosen by the stored bodies. Why those 851: 335 none of the
region boxes it lists fits a region of the sketch (the mitcad#5774
section at the end: boxes kept before an edit of the sketch), 323 a
region it does not list is emptied in the stored bodies, 90 the stored
bodies show no material it adds or removes, 82 a region it does not list
holds new material, 15 the history's states settle its regions, 5 a
region it lists keeps its material, 1 a region it lists holds new
material at too few of its points. Every one of the 851 is still
parametric, its regions chosen by the stored bodies. The reader's counts
by kind are still to be filled: its corpus ctests run in full checks
only, and since mitcad#5774 each shard keeps its counts in
`sldprt-corpus-reads/reader-census-<i>-of-12.txt` in the build's `core`
folder, so the next full check leaves them (the mitcad#5774 section says
how to sum them).

Tests: `contours` (a region read by a point beside the piece of an edge
between the curves before and after it, both ways along a line across a
square and along a whole side; no point where the neighbours do not tell
the piece alone, or a segment is missing), the replay's
`listed_regions` (an addition's and a cut's agreement, region by region,
and the box that fits a region or none), and
the rows of the sign's three contents in
`tools/cli/sldprt-corpus-expected.txt`.

## Offsets, distances to a circle's rim and driven dimensions (mitcad#5462)

The sketches of a feature stream (above) also come in with these, each
only where the sketch's geometry measures the file's value:

- **Distances to a circle's nearest or farthest point.** After a
  dimension's handles (and the last one's u32 0 in newer saves) the node
  keeps a u16 per handle: 1 a circle's or arc's centre (and on points and
  lines), 2 its nearest point, 3 its farthest. A distance (kind 1) with a
  circle or arc measured so comes in as a distance to its rim
  (`SketchTangentDistanceDimension`) from a point, a line, another
  circle's centre or its nearest or farthest point; the replay takes it on
  the side where the sketch has the value. Kind 41 (across an axis) with
  such an end is left out.
- **Offsets of the sketch's own curves (kind 47, `sgSkOffsetDim`).** The
  node keeps no handles. The offset's loop data keeps its signed distance
  (`45 02` and the double) and then the chain of its sources
  (`moSketchChain_c`, segment ids), in some files right after it the chain
  of its results. Where both chains name the sketch's curves and each
  result lies at the distance from one source of its kind (two parallel
  lines, two arcs or two circles about one centre), one result per source,
  it comes in as an offset (`OffsetConstraint`, its sources and results)
  whose dimension (`SketchOffsetCurvesDimension`) drives the distance.
- **Offsets of converted edges (kind 16, `sgOffsetDim`).** The relations of
  type 16 after the node pair each source with its result; read as above.
  An offset of 0 mm, or one with a relation on a curve the sketch does not
  hold, is left out.
- **Driven dimensions.** A driven (reference) dimension is told by its
  schema word, the u16 after the kind: 3 (since mitcad#5506; mitcad#5462
  read the u16 1 two words after the flag in a compound file's stream and
  29 bytes after the value in the record container's, which some driving
  dimensions of the record container keep too, see below). It comes in with
  `isDriving` false, so that it shows what the sketch measures and never
  over-constrains it; a driven offset is left out.

Left out, with their causes: offsets whose results are more or fewer than
their sources (round corners added at outer corners, curves that vanished:
the replay would make them a derived offset, which a sketch of lines and
arcs is not checked for here), offsets of splines and ellipses, and the
kind-47 offsets whose loop data keeps no chain of results (most of them:
of the 1,191 stored distances of kind-47 offsets in the private corpus
and NIST's models, 132 are followed by a chain within 500 bytes and 51
by two; the others keep other data, not read).

How it was checked (study scripts over the streams, not kept): on the
private corpus and NIST's public models, the values of nodes with the
driven mark are round numbers (0.01 mm, 0.001 in, 0.01°) in 72 % of 816
(compound files) and 86 % of 135 (record container) against 97 % of the
other 32,833 and 5,211: a driven dimension shows what the geometry
measures, a driving one the value typed. The words after the handles are
2 on both handles of 35 distances between two circles, 1 and 3 on five
others and 2 or 3 on the circle of some 20 distances from a point or a
line; 1 everywhere else.

Tests: the unit tests of `dims` on excerpts of NIST's public models
(`a_sketch_offset_s_curves`: CTC 2's offset of twelve curves by 8 mm;
`distances_to_a_circle_s_nearest_and_farthest_points`: FTC 6's distances
from a point to one circle's nearest and another's farthest point).

## Driven dimensions by their schema word, and the sketch offsets not read (mitcad#5506)

**Driven dimensions.** The u16 after a feature stream's dimension kind (the
schema word, 2 or 3) is 3 on a driven dimension and 2 on a driving one;
`dims::feature_value_node` reads it so. Checked on the private corpus and
NIST's models (study scripts over the streams, not kept): of 20,094 value
nodes in compound files, the 407 of schema 3 keep values that are round
numbers (0.01 mm, 0.001 in, 0.01°) in 71 %, the 19,687 of schema 2 in
96 %; of 5,344 in the record container, the 101 of schema 3 in 83 %, the
others in 96 %. Every node of schema 3 keeps the u16 1 mitcad#5462 read as
the driven mark (two words after the flag in a compound file, 29 bytes
after the value in the record container), and no node of schema 2 in a
compound file does but two; in the record container 34 nodes of schema 2
keep it, their values round in 94 %, as typed ones. Those 34 drove after
this change; they are driven again since mitcad#5535 (see [Driven
dimensions confirmed by their stored
values](#driven-dimensions-confirmed-by-their-stored-values-mitcad5535)).
NIST's FTC 6 keeps its 3 in distance from a point to a line of schema 3.

**Offsets of the sketch's own curves (kind 47) not read.** Of the 162 kind-47
value nodes of the corpus and NIST's models (flag 0), 3 come in (CTC 2's
8 mm offset and two of the corpus); the others, by cause:

- 131 keep no chain after any copy of their stored distance. In a
  compound file the loop data (`moOffsetEdgeData_c`) ends in a count and
  the offset's loop as an XT wire body in a compressed block, whose edges
  carry an `EDGE_ID_` attribute of small numbers, not segment ids: neither
  the sources nor the results are named by segment. In the record
  container the count is followed by 6-byte references (a class tag, a u16
  and a u16 segment id); on one part the curves they name lie at the
  offset's distance from none of the sketch's curves. Reading them needs
  an XT reader of the block and a match of its edges with the sketch's
  curves.
- 14 keep one chain: its curves are the results, the sources named
  nowhere (NIST's CTC 5: a closed loop of four lines and two arcs 29.21 mm
  from lines of the sketch whose records keep the segment id 0, which no
  chain can name), or chains of other objects. Taking the sources as the
  curves that lie at the distance would be a guess, not the file's.
- 14 keep two chains that do not pair: a slot whose ends the offset capped
  (one chain holds both sides and the caps), a mirror copy of the source
  chain, single circles of other features, ids the sketch does not hold;
  and NIST's CTC 2 offset of six lines by 45 mm, whose twelve results are
  its six offset lines and six sketch fillets of 8 mm made after it (not
  corners of the offset, whose radius would be the distance). Given as an
  offset, MitCad's offset would join its results at sharp corners against
  the fillets, so it is left out.

No offset of the corpus or NIST's models has rounded corners of its own
or sources that vanished (results more or fewer than the sources, with
chains that name them): the reader keeps pairing one result per source.
Offsets of splines and ellipses: none of the chains read names a spline,
and the sketch reader reads no ellipse (`sketch::Curve` has none), so an
offset of an ellipse cannot name its curves.

**Other cases left out.** Kind-16 offsets of 0 mm (526 value nodes):
MitCad's sketch offset takes no zero distance (the replay's
`sketch::groups::offset` rejects "a zero offset"). Kind 41 (a diameter
across a revolution's axis) measured to a circle's nearest or farthest
point: none in the corpus or NIST's models (all 1,754 measure to a centre
or a line), and MitCad's linear diameter measures a point or a parallel
line only (`mitcad_sketch` `DimensionKind::LinearDiameter`).

Tests: `dims::tests::the_schema_word_tells_a_driven_dimension` on a node of
the private corpus (a 1.18 mm distance of schema 2 with the word that
mitcad#5462 read as the mark: it drives; made schema 3 it is driven).
(mitcad#5535 replaced it with
`the_mark_tells_a_driven_dimension_of_schema_2`: that node is driven.)

## Sketch offsets named by their stored points (mitcad#5509)

An offset of a sketch's own curves (kind 47) whose data keeps no chains
of segment ids that pair (above) is now named by what its loop data
stores (`history::offset_loop`, called from `dims::feature_sketch` after
`offset_chains`):

- **The loop data.** Before the offset's profile data
  (`sgPGMProfileData_c`, then `sgPGMLoopOffsetData_c` with a first and a
  last id and a u16 count, and an `sgPGMLoopOffsetEdgeData_c` of one u32
  per source curve) it keeps a u32 count of the offset's source curves
  and as many ids counting up by one (the offset's own numbering: 5 to 9
  on a part whose five sources have the segment ids 8 to 14 and its
  results 15 to 19, 48 to 59 on NIST's CTC 2, whose sources are 46 to 57;
  not the segment ids, and no other numbering of the sketch found), 8
  bytes, the signed distance (a double), a point on one of the results and
  that point's foot on its source (three doubles each, in the sketch's
  coordinates, z 0), and `02 00` (`offset_loop::loop_data_at`).
- **The curves.** The one curve that holds the stored source point (within
  0.01 µm; a point at a joint or on two curves names none) and the chain
  of curves joined end to end with it, each joint joining exactly two
  curves of its kind (construction curves with construction curves, drawn
  ones with drawn ones), are the sources; the same through the stored
  result point gives the results. Both must have the stored count of
  curves and pair one to one at the distance as the replay pairs them
  (`dims::offset_pairs`); then the offset comes in as the others do, its
  dimension driving its distance.

How it was checked (study scripts over the streams, not kept): on the
private corpus and NIST's models, 587 copies of such loop data (a part's
offsets counted once per copy of the data in its stream) keep the count,
the ids counting up, the distance and the two points so. On the sketches
read, the stored result point lies on a result and the source point on
the curve it is the offset of wherever chains also name them (NIST's
CTC 2's 8 mm offset: the result at (-101, 256.58) mm, its source at
(-109, 256.58) mm). By the rule above 33 of the 587 come in; the others,
by cause: in 461 a stored point lies on no curve the sketch holds or on
more than one (splines, the sketch's lines projected from the body's
edges, which are not read, picks at a joint or on overlapping lines),
in 50 the results' chain holds more curves than the sources (an open
chain offset with its ends capped), and in 43 the sources' chain is
shorter or longer than the stored count (sources that are not one chain,
or a chain with a third curve at a joint). Construction curves count only
with each other: NIST's CTC 2's 45 mm offset, which mitcad#5506 leaves
out, stays out (its drawn results, six lines and six fillets made after
the offset, are one chain of twelve; the six construction lines at its
sharp corners are not taken for its results).

What the ticket of mitcad#5509 supposed and the bytes do not show:

- The compressed block after the loop data in a compound file (an XT
  wire body whose edges carry an `EDGE_ID_` attribute) holds the outline
  of the face the sketch lies on (on a corpus part a 100 by 88 mm
  rectangle and its three holes, numbered 1 to 7), not the offset's loop;
  references to that face's edges of the body follow it. Its numbers name
  no curve of the offset.
- In the record container the data is followed by the sketch's closed
  loops (a class tag and a u16 count of loops, each a list of handles, a
  class tag and a line's or circle's place, as dimensions name curves),
  then the chains of the contours a feature chose; on a corpus part the
  loops are the offset's four construction sources, two circles and its
  four results, every closed loop of the sketch, so they do not tell the
  sources from the results by themselves.
- NIST's CTC 5's 29.21 mm offset (its loop data's count 3, one chain of
  six segment ids after it) is not read: its stored source point
  (-25.4, 0) mm lies on a line projected from a body edge (a record named
  `Edge`, segment id 0, from (-25.4, -92.84) to (-25.4, 92.84) mm), which
  the sketch reader does not read as a curve (`sketch::read_with`, lines
  projected from model edges stay not read, mitcad#5448), and a drawn line
  of the sketch lies over it; the chain after the data is a closed contour
  of six curves of which three are the offset's results (the line at
  x = -54.61 mm and the two arcs), so no walk through the stored result
  point stops at three. Reading it needs the lines and arcs projected from
  the body's edges read as reference curves, and the results named by the
  offset's ids, whose numbering was not found.

Tests: `offset_loop::tests` on bytes of two corpus parts: an offset of five lines by 8 mm in a compound
file through `feature_sketch` with its node (and left out with a result
line missing or both chains cut to four;
`an_offset_named_by_its_stored_points`), an offset of a construction
rectangle by 2 mm in the record container
(`an_offset_of_construction_lines_by_its_stored_points`), and the picks
that name no curve (`a_stored_point_names_one_curve`).

## Converted curves, and sketch offsets across chains and splines (mitcad#5533)

**Converted curves.** The lines, arcs and circles a feature stream's
sketch converts from model edges or other sketches' curves (a record
that keeps the reference's objects and its name, `Edge`, `Line3@Sketch4`,
`Arc2@Sketch7`, then its segment between points of the sketch's own) are
read as the lines projected from planes are (mitcad#5448): construction
curves that stay where the reference is (`isReference`), in their places
among the line or circle records, so that dimensions and relations that
name them come in (`sketch::read_with`, `Sketch::converted`). The curve is
the one the file projected: its points are the sketch's. They keep no
segment ids (no chosen contour takes them, as before), and the guesses
that look for a sketch's lines over a stored wall (`sketch_lines`,
`sketch_arcs` in `design.rs`, for fillets' and chamfers' edges) leave
them out, as before; splines converted from other sketches stay not
read. A plane's or axis's name the tree keeps still makes a projected
line, any other name a converted curve.

**Offsets named by their stored points** (`history::offset_loop`), what
mitcad#5509 left:

- The chains are walked over the sketch's curves as they are drawn: of
  curves drawn over each other one (the sketch's own before a converted
  one, a drawn one before construction), and construction and drawn
  curves join (NIST's CTC 5's sources are a drawn line between two
  construction lines). A stored point may lie on several curves (a
  joint, a converted edge under a drawn line); each is tried.
- **One chain.** The sources are a chain of the stored count of curves
  through a curve the source point lies on, the results one through a
  curve the result point lies on (each way through a joint of three or
  more curves is a chain, `offset_loop::paths`), both closed or both
  open, of the same kinds (a line's offset a line, an arc's an arc, a
  spline's a spline), paired at the distance as the replay pairs them,
  and for open chains each free end of the results at the distance from
  one of the sources' (an open chain's ends move square to it). Splines
  count where their points lie at the distance within the import's
  0.01 mm. The offset comes in where exactly one such pair of chains
  exists.
- **Several chains.** Where no one chain has the stored count, whole
  chains of the sketch (each joint of exactly two curves) paired at the
  distance make it up: one through the stored points, the others any that
  together give the count, closed ones offset to the same side (outwards
  or inwards, by how far each reaches) as that one. It comes in, one
  `OffsetConstraint` per chain held by the one dimension, where exactly one
  way makes up the count.

What decides the sources, then, is the stored count and the geometry:
the profile data's per-edge words and the offset's own ids (1 to 3 on
CTC 5, 4 to 7 on the corpus's four circles) still map to no numbering of
the sketch found (the words were read later: mitcad#6101, below), and no caps were found among the offsets. The capped ends
mitcad#5509 supposed (results' chains longer than the sources') are the
results of the stored count continued by curves drawn after the offset:
CTC 5's results are a U of three construction lines, and the loop of six
the README of mitcad#5509 took for them runs through a drawn line over
the U's bottom.

How it was checked (study scripts over the streams, not kept; numbers of
distinct offsets, by part, sketch, distance and stored point): the private
corpus and NIST's models keep 625 copies of such loop data, 552 distinct
offsets. By mitcad#5509's rule 34 come in; now 296 (294 as one chain, 2
as several: four circles by 28 mm, eight by 11 mm), all 34 among them.
Of mitcad#5509's groups: stored points on no single curve, 200 of 432 now
come in; results' chains longer than the sources, 56 of 60; sources not
one chain, 5 of 25. Left out, by cause:

- 176 whose stored source or result point lies on no curve read: all but
  one in sketches whose offset's own spline copies keep only their two
  end points (the copy's record holds the knots 0, 0, 1, 1 and the two
  ends; its shape the file derives from the source and does not store),
  read as straight two-point splines, or spline records that hold no
  knots at all (read as lines): the stored points lie on none of the
  curves read (on one such part 9.8 mm from the nearest), and the file
  keeps no shape for those copies to read.
- 42 where no chains of the stored count pair: 41 in such sketches, where
  the results' chain runs through those copies; one offset of 12 curves
  whose sources' chain has 11.
- 38 that more than one way makes up: 37 offsets of several open chains
  where a chain lies at the distance from two others (a bar's outlines
  offset by the same distance twice), each chain pairing both ways and an
  open chain having no outward side to choose by; one of four curves with
  five ways.

Tests: `sketch::place_tests` (`a_plane_s_projected_line_is_read` with a
model edge's line, `an_arc_converted_from_a_model_edge_is_read`,
`records_not_read_take_their_places`); `offset_loop::tests` on
corpus bytes: a spline by 2 mm (`an_offset_of_a_spline`),
the curves a point lies on and the view of curves drawn over each other
(`the_curves_a_stored_point_lies_on`), and mitcad#5509's three; and the
ctest `sldprt.nist_ctc_05`.

## Trimmed splines, offset copies and spline records without knots (mitcad#5539)

mitcad#5533 left out the sketch offsets whose stored points lie on no curve
read, in sketches whose spline copies keep only their two ends. What the
file keeps there:

- **Trimmed splines.** A spline the sketch trims keeps its whole curve in
  its record; its segment runs between two points along it. The reader
  took only splines whose control points end at the segment's ends and
  left the others out, so the stored points that lie on them lay on no
  curve. Of the 1,090 shaped spline records of the sketches of offsets
  with loop data in the private corpus, 216 end off their curve's ends; in
  172 both ends lie on the curve within the import's 0.01 mm (90 within
  0.1 µm, 44 within 1 µm, the others within 10 µm): each is now read as
  the part of its curve between them (`Spline::between_ends`: the curve
  cut there by knot insertion, exactly its points, run from the segment's
  start to its end, its end control points put on the ends). In the
  others an end lies off the curve; they stay out (30 splines, not the 44
  counted here first; why: mitcad#6101, below).
- **The offset's copies.** The construction spline records of segment id 0
  that keep the knots 0, 0, 1, 1 and two control points (496) keep no
  shape: the compressed block after one holds an XT body of its two end
  points only. Each lies between the ends of a spline record of its sketch
  (291) or between the ends of a trimmed record's whole curve (188): the
  copy is that curve, the offset's source or result as it was offset, and
  is read so (a spline written twice where it is the record's own); 5 lie
  between no record's ends and stay straight. On a corpus part a drawn
  spline trimmed 61 mm before its curve's end is offset by 9 mm: the
  stored source point lies on its curve, the other spline is 9 mm from
  the whole curve, not from the trimmed part, so the copy is a side of the
  offset (its result, as mitcad#6101 found; taken for its source here).
- **Spline records without knots** (626 records, 228 bytes, the spline
  kind word without the knots and control points) were read as lines.
  They are splines: one between the ends of a spline record of its sketch
  (154) or of a record's curve (4) is that curve; the others (on a corpus
  part the results of an offset of splines whose dimension keeps no loop
  data; no shape for them was found in the sketch) are read as splines
  kept by their two ends (straight, where the lines were, no longer
  lines).

How it was checked (study scripts over the private corpus's feature
streams, not kept; offsets with loop data counted by part, distance and
stored points, 604): both stored points lie on a curve as read in 381
before and 511 after, none fewer; the 93 others lie on curves the reader
does not read (projected body edges, splines converted from other
sketches) or on splines 0.1 mm off their segment's ends.

**Several open chains each at the distance from two others**
(mitcad#5533's 37 offsets of a bar's outlines offset twice by the same
distance) were left out here; mitcad#6101 reads them.

Tests: `sketch::trim_tests` on records of a corpus part
(`a_trimmed_spline_and_its_copy`: a spline from 4 to 11 whose curve runs
on 61 mm to 5, read as its part of 27 control points, and the copy from 4
to 5 as the whole curve; `a_spline_record_without_knots`: with a spline
record between its ends one curve of both segment ids, alone a spline
kept by its ends; `a_part_of_a_curve`), and
`offset_loop::tests::an_offset_of_a_spline_the_sketch_trims`: the 9 mm
offset of that part's copy comes in, its stored source point on the copy
and the trimmed part, the trimmed part alone no source.

## Driven dimensions confirmed by their stored values (mitcad#5535)

A feature stream's sketch dimension is driven where its node keeps the
mark mitcad#5462 read (the u16 1 two words after the flag in a compound
file, 29 bytes after the value, before the kind, in the record container)
or the schema word 3 mitcad#5506 read; every node of schema 3 keeps the
mark, so the mark alone tells it (`dims::feature_value_node`). mitcad#5506
had read the schema word alone, which made 34 nodes of schema 2 with the
mark in the record container drive, and 6 in compound files. They are
driven, by two checks over the private corpus and NIST's models (study
scripts over the streams, not kept):

- **The stored value.** A typed value is kept as the double nearest to
  the decimal typed (38 mm as 0.038, 1.25 in as 0.03175), a driven one as
  the geometry measures it, which is that double only where the
  coordinates add up exactly (0.03800000000000002 elsewhere). Of the
  lengths in the record container the nodes without the mark keep a typed
  value in 92 % (4,522 of 4,901), those of schema 3 in 7 % (7 of 99) and
  the 34 of schema 2 with the mark in 6 % (2 of 34: one of them the
  1.18 mm distance mitcad#5506 took for typed, stored as
  0.0011800000000000005). In compound files: 97 % of 32,464 without the
  mark, 19 % of 781 of schema 3; of the 6 of schema 2 with the mark, 4
  keep measured values (0.5192160314845926 m). The earlier count of values
  round to 0.01 mm did not tell these apart: a driven dimension of a
  sketch its typed dimensions define measures round values too.
- **Measures dimensioned twice.** Two dimensions of one measure cannot
  both drive (the sketch would be over-defined), so one of them is known
  to be driven. Of the 31 pairs of nodes in one sketch with the same kind,
  handles and value: on one circle (a radius or diameter twice; 7 pairs),
  between entities of two classes (4) and across an axis (6), each keeps
  the mark on exactly one node. Of the 14 between two points, 9 keep the
  mark (and schema 3) on one node; the 4 with neither node marked join
  points at 45°, a horizontal and a vertical distance, which may both
  drive; the last, of schema 2 on both nodes and the mark on one,
  measures 1 m twice between two points on one horizontal line: that node
  is the driven one.

Where a sketch keeps both, `dims::feature_sketch` gives the measure once,
driving, also where the driven node comes first in the stream (it kept the
first before). No reported part under `MITCAD_MITCAD_REPORTED` and none of
NIST's models keeps a node of schema 2 with the mark.

Tests: `dims::tests::a_repeated_distance_is_driven_by_its_mark` on the
corpus part's two distances of 1 m (the marked one driven, one driving
distance between the points), `the_mark_tells_a_driven_dimension_of_schema_2`
on the measured 1.18 mm distance (driven; without the mark driving; of
schema 3 driven).

## Parametric sketches traced to their parts (mitcad#5581)

The bundle check that carried mitcad#5533, mitcad#5535 and mitcad#5537
together counted 4121 parametric sketches against 4149 before. Its
`sldprt.corpus.*` logs held only sums; the reports the corpus test keeps
per part (`<content id>.json` in its work folder; since mitcad#7568 in the
archives `reports-<k>-of-48.tar` there) did not: compared with
the check before (which carried none of the three), 29 distinct parts (32
with their copies) each lost one parametric sketch, all of them for one
reason, the replay's note `left out: an offset whose corners MitCad's
offset does not make as the file's`, and no part changed otherwise. They
are one family of similar parts; in each, the sketch on a face holds an
offset that the sketch reader names only with mitcad#5533's converted
curves read (the notes of its entities not read fell from 5 or 6 to 3).
The replay makes that offset as a derived one (round corners or a chain
with a spline, MitCad's offset computed from the source chain after every
solve), and no solve with it kept the file's geometry, so the sketch came
in without it, partial. Without mitcad#5533 the offset was not read and
the sketch counted parametric. mitcad#5535 and mitcad#5537 changed no
part's count.

So that the next drop is traced from the log alone:

- The corpus test prints each part's sketches (`sldprt corpus: sketches by
  part (parametric/read): <content id> <parametric>/<read>, …`, twenty to
  a line; `-` where the history was not replayed, `xN` for a file N parts
  hold) and each sketch of a replayed history that did not come in
  parametric (`sldprt corpus: part <content id>: sketch #<place in the
  history> <outcome>: <the replay's notes of it>`; no feature names, the
  part's file name and stem replaced). Two checks' logs compared line by
  line name the parts and sketches whose counts moved.
- The replay's note of a sketch whose derived offsets are left out says
  how the solves that kept them missed: `(with it, the closest solve moved
  points up to <d> mm from the file's)`, or `(with it, the sketch was not
  made)` where the model refused it (`features::offset_left_out`).

Tests: `features::offset_left_out::tests` in `mitcad-import-replay`.

## The orientation of a distance between two points (mitcad#5537)

A feature stream's distance between two points (kind 1) now takes its
orientation from the file, not from its value: before, `dims::feature_measured`
took it aligned where the points are that far apart, else horizontal where
their x differ by it, else vertical, so a horizontal and a vertical
distance of one value between the same two points at 45 degrees were both
taken for horizontal, and the second was dropped as a repeat or kept as a
second horizontal one. The value node's bytes, from the value to the
words after the handles, are the same in both.

- **Where the orientation is.** A dimension node is the parameter of its
  dimension's object, which starts right before the node: the object's
  class (a declaration, or the tag of a class declared earlier), then a
  u32 0, then the node's own class tag and name. Its class is the kind of
  dimension: `sgPntPntDist` an aligned distance between two points,
  `sgPntPntHorDist` a horizontal one, `sgPntPntVertDist` a vertical one;
  `sgLLDist` and `sgPntLineDist` (kinds 1 and 41), `sgCircleDim` (3 and 15),
  `sgAnglDim` (2), `sgSkOffsetDim` (47), `sgOffsetDim` (16) and
  `sgSplineLengthDim` (1) the others.
- **Classes by their tag** (`dims::dimension_classes`, read once per stream
  with the handle tags). A class is declared once, at its first object;
  later objects refer to it by its index, which the archive assigns as it
  writes classes and objects, so the index cannot be counted without
  walking every object. The references are tied to the stream's
  declarations of dimension classes (every `sg…Dim` or `sg…Dist` declared
  in the stream) in order: the larger index the later declaration, each
  reference to one declared before its first node and fitting its nodes'
  kinds. A reference whose class is the same in every such tie takes it;
  one with a choice takes none, and its distance's orientation is taken
  from the value as before.
- **The distance** comes in in its class's orientation, and only where the
  points measure the value in it (within 0.01 µm). The repeat check of
  `dims::feature_sketch` compares the orientation too, so a horizontal and
  a vertical distance between the same points both come in.

How it was checked (study scripts over the streams, not kept): in the
private corpus, the five pairs of flag-0 distances of one value between
the same points under one sketch, both driving: in four (three compound
parts, one in the record container) one is of `sgPntPntHorDist` and the
other of `sgPntPntVertDist` (in three declared at the two nodes, in one
both references); the fifth pair keeps the same class twice (a repeat).
Of the 31,424 flag-0 distances between two handles whose class is a
reference, the tie settles 31,166; tied by the order alone, none of the
5,257 references it settles takes a class that does not fit its nodes'
kinds, and the kinds' check never chose a different class than the order.

Tests: `dims::tests::a_horizontal_and_a_vertical_distance_at_45_degrees`
on a corpus part's bytes of such a pair (both declared): one vertical and
one horizontal distance, both driving, and the vertical one left out where
the points do not measure it vertically;
`a_distance_s_class_by_its_reference` the same nodes referring to the
classes by index, and a reference with a choice of classes, which is not
tied.

## Derived offsets whose results meet where the file's curves cross (mitcad#5533)

With mitcad#5533 a family of similar parts lost one parametric sketch each
(29 distinct parts in bundle-dev-1072, see mitcad#5581's section). The
reader now names the offset in a sketch on one of their faces: arcs and
splines that run on smoothly, offset by 14 or 15 mm. The replay makes it a
derived offset, which MitCad computes from the source chain
(`import-replay`, `sketch::groups::spline_offset`), and no solve with it
kept the file's points, so the sketch came in without it, partial.

The study over the private corpus gives the cause. The file's offset
splines are another program's approximation: 2e-3 to 9e-3 mm from the
exact offset (the median 5e-3 mm, over the 226 named offsets with a
spline). Their free ends lie on the exact offset of the sources' ends
within 1e-9 mm, but the curves of a chain meet where the file's spline
crosses its neighbour's offset. Where the two run on nearly tangent (at
most 0.7° between them), that crossing lies 0.05 to 0.09 mm along the
curves from where MitCad's offset joins them: the exact offset of the
sources' joint. This holds for all 104 such joints, in 26 parts of the
family. Each of those joints lies within 3e-4 mm of the exact offset, so
the curves are the file's within the import's geometric tolerance and only
their shared point slid along them. Measured as a point, though, it moved
0.05 to 0.09 mm, more than the tolerance.

The replay's check of a solve (`features::SketchCheck::within`) now
measures such a joint by how far the file's point lies from the solved
curves that meet there, or from the solved point where that is nearer
(`features::offset_joints`). A joint is a point where two results of a
derived offset meet and no other curve of the sketch goes through. Every
other point is measured as before, and a solve that moves points by more
than 1e-4 mm is still the file's sketch only where it keeps the file's
regions.

The corpus summary (`sldprt.corpus.*`) gives the after numbers; the
bundle check that held fix-5533 last (bundle-dev-1096) did not keep its
logs.

Tests: `features::offset_joints::tests` in `mitcad-import-replay`: the
joint of an arc and a line run on from it, and none at a point another
curve shares or of an offset that is not derived; that joint 0.087 mm along
the line counts as on the curves, 0.05 mm off them as 0.05 mm, and a point
that is no joint by how far it moved. The parts of the family are rows of
`tools/cli/sldprt-corpus-expected.txt`.

The bundle check after this change (bundle-dev-1142) still left the offset
of that part's last sketch out, but not for its joints: the model refused
every sketch with the derived offset kept, so no solve was measured (the
note "with it, the sketch was not made"). The model refuses a derived
offset where a constraint or dimension names what it computes, beyond a
Coincident of a point of the sketch, a Tangent of a circle or an arc and a
Perpendicular of a line (`check_derived` in `core/sketch/src/def.rs`), and
where it cannot compute the offset from the solved sources. The note now
adds the model's first refusal in its own words ("the model refused the
sketch with that offset: …"), so that the narrow test's output and the
corpus logs give the cause.

The next check (bundle-dev-1151) gave it: "point p12 does not exist". The
model's solve leaves out what a derived offset computes, its curves and
their points (`core/sketch/src/solve.rs`), and the part's sketch has lines
that run on from the offset splines' free ends at those very points, so
the lines named points the solve does not have. The model takes such a
touch as a Coincident of a point of the sketch with the computed point,
held on the exact offset of the source. The replay's sketch translation
(`sketch::derived_points` in `mitcad-import-replay`, for every import that
translates a sketch) now gives each curve that shares a point with a
derived offset's curves a point of its own at that place, held there by a
Coincident, with the shared point's file position as its own. Tests:
`sketch::derived_points::tests` (a line run on from a result's end gets its
own point held at it; nothing changes without a derived offset).

The closing review (publish-dev-1210) found 15 sketches of 14 parts still
partial with the offset refused in the model's words: a constraint or
dimension names a computed point (`k6: p9` in 8 parts of one family,
`k1: p2` and `k2: p6` in 3 each). The result splines' ends are the file's
own points (`groups::spline_offset::derived` keeps them), so the file's
relations at those ends name computed points. The curves that ran on from
them were given points of their own, but a relation at the shared end (a
Tangent or Smooth of two of those curves, whose model form names the
computed point it is at), a result's end on a curve of the sketch, a
relation between points or a dimension still named the computed point, and
the model refuses every such relation but a Coincident of a point of the
sketch with it. `sketch::derived_points` now gives each computed point that
the sketch's own curves, relations or dimensions name one point of the
sketch at its place, held by one Coincident; the curves, the refused
relations and the dimensions all name it (two curves that met there still
meet), and the Coincidents the model holds as they are stay. Tests:
`sketch::derived_points::tests` (curves sharing a computed point share one
held point; a Tangent at it and a result's end on a curve of the sketch, a
relation between points and dimensions name the held point; the
Coincidents the model holds stay). The remaining corpus counts are in
the next bundle check's `sldprt.corpus.*` logs: the lines
`sldprt corpus: sketches by part (parametric/read)` and the
`sldprt corpus: part …: sketch #… partial` lines with "the model refused
the sketch with that offset".

The bundle check after it (bundle-dev-1214) brought the `k1` and `k2`
parts in whole; the `k6` part got past `k6` and stopped at the next
refusal: a point of the sketch held at a trimmed inner corner of the
offset (`k2: p11`, where two results cross and are cut), which the
model's hold refused because the corner moves along both results as the
source changes. Holding it on both exact offsets is what that corner is:
`offset_hold`'s `at_crossing` now writes two `PointOnOffset`s on the
point, one on each source curve with a parameter of its own (a line's
free along its line, an arc's round its circle, a spline's within its
source), so the point is where the two offsets cross and has no freedom
of its own. Test: `offset_hold_5533_tests` in `mitcad-sketch` (a line
and a spline whose offsets cross: the point is on both, at the offset's
own corner, keeps the source's degrees of freedom and follows when the
spline moves).

The next check (bundle-dev-1217) showed the `k6` part's corner is a sharp
one: the offset runs on straight past a spline's end along its end
tangent to cross the neighbour's offset (the file's offsets have sharp
corners), and the hold refused a point past the spline's end. The
solver's point on an offset now runs on the same way past a spline's end,
`S(end) + (t - end) S'(end)` with the end's normal, when the range it is
given reaches past it (`offset_frame` in `mitcad-solver`; without such a
range a point stays within the spline as before), and `at_crossing`
starts the spline's parameter where the corner is along that run on.
Only a sharp corner past an elliptical arc's end stays refused (the
solver's ellipse runs round, not straight on), in words of its own.
Tests: `offset_hold_5533_tests` (a sharp offset whose corner lies past a
spline's end) and the model test
`a_point_at_a_trimmed_inner_corner_is_held_where_the_offsets_cross` (the
inward offset's trimmed corner, refused before).

## The listed regions' census, boxes off their sketch's plane, and choosers of regions and contours (mitcad#5733)

What mitcad#5499 left open: the census of its section, whether the
sprocket parts' first extrusions take the regions their file lists, and
which cut lists the three regions the stored bodies show emptied on the
1044-face sign.

**Why the census was not counted.** The reader's corpus ctests
(`sldprt.corpus_reads.1` to `.12`) are in `FULL_ONLY`
(`tools/ctest-fingerprints.py`): only a full check (`check-all.sh --full`,
a release) runs them, and a bundle check is a scoped one. Both bundle
checks after mitcad#5499 logged them as "skipped, full check only". In the
check history, of their 3,840 rows 3,744 are skipped. The 96 that ran came
from two full checks of another branch, and a passing ctest's own lines
(the counts) are not kept in a check's log. The counts need one of these
runs, with `MITCAD_SLDPRT_CORPUS` set: the twelve ctests
`sldprt.corpus_reads.*` (their counts summed), or the reader's test whole
(`cargo test --release -p mitcad-sldprt --test read history_corpus --
--ignored --nocapture`, about 23 minutes). The census also counts
`listed regions and contours the replay checks` (below).

**The census of the import.** The corpus import (`sldprt-corpus.cmake`, the
ctests `sldprt.corpus.*`, which bundle checks run) now prints, per shard,
the extrusions whose file lists their regions. Each counts by what the
replay made of the list:

- taken as the file lists it (the note "the regions the file lists");
- taken with the regions the stored bodies show it emptied besides;
- not taken, its regions chosen by the stored bodies.

A line per extrusion not taken gives the part's content id, its place in
the history and why. That reason is the replay's new note on the item,
"the regions the file lists are not taken: …", which names the first
region that disagrees (its area, at how many of its points) or, for boxes,
by how much the nearest region's box misses. So a corpus import's report
names the cause without a trace. The shards' counts summed are the second
count of the mitcad#5499 census.

**Boxes off their sketch's plane** (`listed_regions::fitting_box`). A part
copied from another whose sketch's plane has moved since keeps its
regions' boxes on the old plane: on three sprocket parts the boxes lie
11 mm off along the sketch's normal (the reader's measure, `contours`).
Compared in 3D, those boxes fitted no region, so the list was no list,
and the first extrusion was chosen among all the sketch's regions. A box
is now compared within the sketch's plane: the distance from its centre to
the region box's centre, less the part along the normal, and the two
diagonals, within 2 % of the file's diagonal and 0.05 mm as before. A
region box keeps its diagonal when its plane moves along its normal. A box
that the sketch's edit moved within its plane still fits none. Where no
box fits, the reason (in the note and the trace) gives how far the nearest
region's box is off and how far apart the diagonals are.

**Choosers of regions and contours** (`contours::taken`). A chooser can
list regions and then contours. Before, the reader read both and dropped
the contours wherever regions were listed. Now, where the regions read as
faces of the sketch's loops and the contours read too, both go to the
replay as one list of kind `regions_and_contours`, which the replay checks
against the stored bodies like a first use's regions. A later use of a
shared sketch keeps its listed regions alone, taken as they are, as
before: the sign's band cut is such a later use, and the regions and
contours together turned it to the choice among all the sketch's regions
(seen in a bundle check). How many contours it
lists besides its regions is kept as `_profile_listed_contours_besides`,
counted by the reader's census, and the trace prints them. Where the
contours do not read, the regions alone are taken, as before. A chooser
whose regions read only by points or boxes still drops its contours.

**The trace** (`MITCAD_IMPORT_TRACE`). The decoded list is printed whole;
before, it was cut at 1,500 characters. Each chooser in the extrusion's
span is printed as the file keeps it: per region, the own segment ids of
its listed edges and whether it keeps a box; per contour, its segment ids.
The extrusion takes the first chooser. This shows which cut's chooser
names the sign's three regions: as one of its regions, as a contour after
them, or in another chooser of its span. A listed part's test
(`sldprt.corpus.*`) prints these lines when it fails.

**Left open, needing a run.**

- The two counts (above).
- The sprocket parts: whether their first extrusions now take their
  boxes' regions (the corpus import's count and lines name each part not
  taken and why).

**The sign's three regions, answered by the bundle check's trace** (a
run of the commit before the later uses' fix above). All three of the sign's cuts list contours after their regions:

- The band cut: one region of 50 edges (the band) and one contour of 35
  segments, the outer outline whole. Its region is everything inside the
  outline, so 67 of the sketch's 68 regions; a 535.7 mm2 region among
  them keeps its material in the stored bodies, and the check took none
  of the list.
- The logo cut: one region of 45 edges and one contour of 5 segments; a
  1748.0 mm2 region it bounds keeps its material, so again none was taken.
- The letters' cut: 23 regions (the letters) and three contours of 52, 40
  and 36 segments. Its 26 regions all agree with the stored bodies, and
  the three regions of 2375.8, 12601.1 and 20168.1 mm2 are among them,
  read as new (not in the replay's body before the cut). So the three
  regions are the letters' cut's three contours, which the reader dropped
  before mitcad#5733. The trace also shows 22 later choosers in that
  cut's span, each listing one region and no contour (the last one of the
  letters' regions again). Those 22 are no choosers but
  entries of the sketch's own table of regions
  ([mitcad#6490](#the-sketchs-own-table-of-regions-and-the-walls-of-a-listed-cut-mitcad6490)).

Since a later use keeps its regions alone (above), the letters' cut still
adds the three regions through the stored bodies, as before. Taking its
contours as the file's own choice would need the replay to take a later
use's regions as they are and check only its contours against the stored
bodies. That is left for a ticket of its own: the band and logo cuts
show that a later use's contours can bound regions the cut leaves full.

Tests:

- The replay's `a_box_fits_the_region_of_its_centre_and_size_or_none`: a
  box 11 mm off along the normal fits, on a plane through the origin and
  on a tilted one; 11 mm off within the plane fits none, and the miss is
  told in millimetres.

## The sign's three regions from the letters cut's contours, and the census's sources (mitcad#5769)

What mitcad#5733 left open: the census numbers, whether the sprocket
parts' first extrusions take their boxes' regions, and the sign's three
regions taken from the letters cut's own contours.

**A later use's contours, checked alone.** A later use of a shared sketch
whose chooser lists contours besides the regions it takes as they are
keeps those regions as before (`_profile_listed`), and the regions its
contours bound now go to the replay as `_profile_listed_contours`
(`contours::contour_profiles`; their number stays
`_profile_listed_contours_besides`). The replay (`features.rs`, before the
later use's last-cut check of mitcad#5499) checks them with
`Importer::listed_set`, given the regions taken as they are (`as_is`):
only the regions the contours add are checked, each as a first use's
listed region is (a cut's must be emptied or have had no material before
it, an addition's must hold new material or be emptied later); the
regions taken as they are and those it does not list are not checked.
Where every one agrees, they are added to its regions as the file's own
choice (exact; the note "the regions the file lists"), and the later use's
last-cut check then runs on the regions and contours together. Where one
does not, the regions are taken alone, as before, and only the trace
(`MITCAD_IMPORT_TRACE`) says why; the item's note is unchanged.

On the 1044-face sign, the letters cut lists 23 regions and three contours
(52, 40 and 36 curves): the three regions of 2,375.8, 12,601.1 and
20,168.1 mm2 that the stored bodies show it emptied. They are now taken
from its own list, not from the stored bodies, and its note says "the
regions the file lists" instead of "the regions the file lists and those
the stored bodies show it emptied". The band cut's contour (its outer
outline whole) bounds a 535.7 mm2 region and the logo cut's contour a
1,748.0 mm2 region that the stored bodies keep full, so both take their
regions alone, as before.

**The census's sources.** Both counts need lines a check does not keep:

- The reader's counts by kind (listed regions, listed contours, listed
  regions by points, listed region boxes, listed regions and contours the
  replay checks, beside the extrusions choosing among all the sketch's
  regions; since mitcad#5769 also the later uses whose contours the
  replay checks) come from the reader's corpus test only. Its ctests
  (`sldprt.corpus_reads.*`) run in full checks only, so it is run alone,
  its output kept: `history_corpus` of the `read` test of `mitcad-sldprt`,
  in release, with `--ignored --nocapture` and `MITCAD_SLDPRT_CORPUS` set
  (about 23 minutes).
- The import's counts (taken as listed, taken with the regions the stored
  bodies show emptied, not taken) are printed by each `sldprt.corpus.*`
  shard, and each shard now also writes them, with its lines of the
  extrusions not taken, to `listed-census-<shard>-of-<shards>.txt` in its
  work folder (`build/dev/tools/cli/sldprt-corpus`). The counts summed
  over those files after a check are the census (with the
  `listed-census-slow-<shard>-of-<shards>.txt` of the
  `sldprt.corpus_slow.*` tests, where there are any; they run twice a day.
  Each file's first line says when it was written. Files
  `listed-census-small-*` and `listed-census-large-*`, and those of another
  number of shards, `-of-24` and `-slow-…-of-6`, are from before
  mitcad#6059's deals and not part of it).

The import's count could be read only in part: the reports of the
corpus import's work folder are overwritten by each check, and when this
was written the folder held the reports of 148 contents from the
bundle-dev-1137 check (the mitcad#5733 code) and the rest from a later
check of code without mitcad#5733. In those 148 contents, 338 extrusions'
files list their regions: 152 take them as listed, 2 take them with the
regions the stored bodies show they emptied, and 184 are chosen by the
stored bodies. The reasons for those 184:

- 76: a region it does not list is emptied in the stored bodies, and
  nothing after it empties material there;
- 71: none of the region boxes it lists fits a region of the sketch;
- 20: a region it does not list holds new material;
- 15: the stored bodies show no material it adds or removes on either
  side of its sketch;
- 1: a region it lists keeps its material;
- 1: the history's states settle its regions.

**The sprocket parts.** Nine sprocket contents were among those 148. None
of their extrusions takes the regions its file lists. Their first
extrusions (the disc, `Boss-Extrude1`) have no list the replay checks.
Every box list that reached the check fits no region, and each miss is
within the sketch's plane, not along its normal:

| Contents | Extrusion | Nearest region's box: centre off within the plane | Diagonals apart | Allowed |
|---|---|---|---|---|
| 2afb21aa, 3b2a85c1, 52357d39, cb03b77f, e137b5e0 | the first tooth extrusion (`Boss-Extrude2`) | 16.69 mm | 22.91 mm | 1.10 mm |
| 1238c718 | the first tooth extrusion (`Boss-Extrude2`) | 13.10 mm | 30.86 mm | 0.94 mm |
| 8f8ea1bd, a1acaa9c | the first cut (`Cut-Extrude1`) | 6.23 mm | 8.42 mm | 1.58 mm |
| e30e06ce | the first cut (`Cut-Extrude1`) | 62.27 mm | 2.34 mm | 0.79 mm |

The comparison within the plane (mitcad#5733) removed the 11 mm offset
along the normal. What is left is the stale box of the mitcad#5499
section: the sketch was edited after the boxes were kept (regions of
another size, or moved within the plane), so the boxes name regions the
sketch no longer has. The region the extrusion meant cannot be told from
such a box, so the stored bodies' choice stays. Whether the three parts
measured in mitcad#5733 are among these nine is not read here, because the
reader's measure named no content. The other sprocket contents' lines are
in the `listed-census*.txt` files of the next check that runs the corpus
import.

Tests:

- The replay's `a_later_use_s_contours_are_checked_alone`: a later use's
  cut whose regions are taken as they are agrees where its contours'
  region is emptied, whatever its own regions and the regions it does not
  list hold; a contour's region the stored bodies keep full (the band
  cut's 535.7 mm2) disagrees.
- The sign's rows in `tools/cli/sldprt-corpus-expected.txt`: its four
  extrusions replay to the stored body.

## The census of a whole check, boxes kept before their region grew from a corner, and the sprocket parts (mitcad#5774)

What mitcad#5769 left open: the census of a whole check, the reader's
counts by kind, why half of the boxes that fit no region are off by half
their diagonals' difference, and the sprocket parts' first extrusions.

**The import's census** (bundle-dev-1142, summed over the 24
`listed-census*.txt` files of its `sldprt.corpus.*` shards) is in the
census paragraph of the mitcad#5499 section: 1338 extrusions list their
regions, 487 take them as listed, 0 with the regions the stored bodies
show emptied, 851 are chosen by the stored bodies, 335 of those because
none of the region boxes they list fits a region.

**The reader's counts by kind** need its corpus test's output, which no
check has kept. Each `sldprt.corpus_reads.*` shard now also writes its
counts to `reader-census-<i>-of-12.txt` in `sldprt-corpus-reads/` of the
build's `core` folder (`MITCAD_SLDPRT_CENSUS_DIR`, which the ctests set;
`history_corpus.rs`), a line per count (`<count> <what>`), so the next
full check leaves them; summed by what they count over the twelve files,
they are the census by kind ("listed regions the replay checks", "listed
contours the replay checks", "listed regions by points the replay
checks", "listed region boxes the replay checks", "listed regions and
contours the replay checks", beside "extrusions choosing among all the
sketch's regions"). Run by hand, the test keeps them where the variable
points.

**The 335 boxes that fit no region**, by how far the nearest region's box
is off (its centre within the sketch's plane, and the diagonals' lengths):

| Kind | Boxes | Of them a part's first extrusion | Centre off (median, range) | Diagonals apart (median, range) |
|---|---|---|---|---|
| off half the diagonals' difference (within 5 %) | 162 | 141 | 97.00 mm, 0.98 to 487.97 mm | 193.71 mm, 2.00 to 991.35 mm |
| off more than half of it | 138 | 39 | 16.69 mm, 0.17 to 274.76 mm | 17.09 mm, 0.13 to 404.54 mm |
| off less than half of it | 13 | 1 | 4.56 mm, 0.86 to 24.21 mm | 28.81 mm, 2.21 to 77.87 mm |
| the centre within the allowance, the diagonal not | 12 | 2 | 0.00 mm, 0.00 to 2.16 mm | 4.12 mm, 0.24 to 25.26 mm |
| the diagonal within the allowance, the centre not | 10 | 0 | 4.28 mm, 0.52 to 342.00 mm | 0.00 mm, 0.00 to 0.66 mm |

**Why half the diagonals' difference: the boxes are read right, and kept
before the region grew from a corner.** The allowance each miss prints
is 2 % of the file's box's diagonal and 0.05 mm, so it tells the file's
diagonal: 154 of the misses (124 of the half ones) are a part's first
extrusion whose kept box is 498.5 mm across, 22 (17) one 600 mm across;
none is 0. A box read as a point would allow 0.05 mm and be off by half
the region's own diagonal, not by half a difference of two; a box in
other units would be off in centre and size by one factor; one in another
frame would keep its diagonal (the last kind above, 10 boxes). What the
half ones show is a box with one corner of the region's box and a far
side elsewhere: where a side of the region moved with the opposite corner
fixed (a length edited from the sketch's origin), the centres are half
the change apart and the diagonals at most the change, nearly all of it
where the box is long and thin or the change runs along its diagonal (a
shared corner never gives less than half). Solved so (the kept box's
diagonal 498.5 mm, its long side moved by twice the centre's offset), six
of those first extrusions' misses (96.00, 98.00, 141.01, 155.01, 202.51
and 297.01 mm off, 81 parts) give one and the same kept box, 497.4 by
32.3 mm (its short side 32.0 to 32.6 mm): a bar whose length was edited
to 689 to 1092 mm after the box was kept, in parts made from the same
first sketch. Smaller offsets of that kind give a short side of 33 to
41 mm, as the allowance's rounding (the file's diagonal to 0.25 mm) weighs
more there. 10 of the 162 fall short of half the difference by 0.04 to
7.71 mm (five offsets of 45.37 to 134.26 mm at 498.5 mm, by 2.3 to
3.3 mm): no corner is shared exactly; the corner moved too, by at least
that much. The reader's decoding of the box
(`contours::chooser_at`: the centre in metres in the part's space, then
the diagonal) is the one that fits 929 regions within 1 %; nothing in it
is to be fixed.

**Not taken.** Such a box names the region as it was before the edit;
which region of the sketch now it became is not in the box, and taking
the region whose box shares its corner would be the import's guess, not
the file's choice. So the stored bodies still choose, as before: all 335
extrusions are parametric, and in the reports the corpus import's work
folder held after the check, the parts of 290 of them (of 154 of the 162
half ones) replay to their stored bodies. The import's note now says which
misses are of this kind: where a box with one corner of the nearest
region's box and the file's box's centre, on the region's side of that
corner, has the file's box's diagonal within the allowance
(`listed_regions::shares_corner`), the reason ends "the two boxes share
a corner: the region grew or shrank from that corner after the file kept
its box". The next check's `listed-census*.txt` lines count them. The
other kinds stay for the causes the table gives in mm: a region moved
within the plane (the diagonal within the allowance), resized about its
centre (the centre within it), grown about a point inside it (off less
than half the difference: no corner shared), or edited in both directions
(off more than half; the next census tells which of these share a
corner).

**The sprocket parts.** The corpus has 22 sprocket contents. For each,
the first of its extrusions whose list the census names as not taken
(the disc or hub before it lists nothing the replay checks); none of
those misses is one the reader reads wrong, so none comes to take the
file's regions, and each keeps the stored bodies' choice:

| Contents | That extrusion | Why its list is not taken |
|---|---|---|
| 2979c693, 2afb21aa, 2e9e39c0, 3b2a85c1, 49063a7c, 52357d39, cb03b77f, e137b5e0, e5cee611, f03c89eb | the first tooth extrusion (item 3; the disc, item 1, lists nothing the replay checks) | its box 16.69 mm off within the plane, the diagonals 22.91 mm apart (1.10 mm allowed): off more than half the difference |
| 1238c718, 3ad196fb | the first tooth extrusion (item 3) | 13.10 mm off, 30.86 mm apart (0.94 mm allowed): less than half, no corner shared: the tooth grew about a point inside it |
| 2f7f88b4, d1f1eb3f | the first cut (item 5, after the revolved hub) | 62.26 mm off, 2.11 mm apart (0.79 mm allowed): moved within the plane, nearly its size |
| e30e06ce | the first cut (item 5) | 62.27 mm off, 2.34 mm apart (0.79 mm allowed): the same |
| 3a08acf7 | the first cut (item 5) | 6.11 mm off, 8.24 mm apart (1.58 mm allowed): more than half |
| 8f8ea1bd, a1acaa9c | the first cut (item 5) | 6.23 mm off, 8.42 mm apart (1.58 mm allowed): more than half |
| 4c5597cc | the first cut (item 5) | 3.74 mm off, 1.97 mm apart (0.19 mm allowed): moved more than resized |
| cf0cc29f | the first cut (item 5) | 0.98 mm off, 2.03 mm apart (0.11 mm allowed): within 5 % of half the difference, 0.03 mm short of it |
| 4fd98900 | the first extrusion (item 1) | a region of 76.8 mm2 it does not list holds new material at 69 of its 69 points |
| cd63b624 | none | no extrusion lists regions the replay checks |

In the reports the work folder held after the check, 18 of the 22 replay
to their stored bodies and 4 (2f7f88b4, 49063a7c, a1acaa9c, d1f1eb3f)
are replaced by them; what differs there is not read here. The three
parts mitcad#5733 measured 11 mm off along the normal are fitted within
the plane since; the reader's measure named no content, so which of these
they are is not told.

## The corpus dealt by its parts' times (mitcad#6059)

The ctests `sldprt.corpus.*` were every eighth of the small files and every
sixteenth of the files over 1 MB, and nine of the 24 took 103 to 163 s in
the bundle checks. The reports of two checks show why: a test runs two
imports at once and takes about half its imports' time and 14 s besides,
never less than its longest import, and the parts of a minute or more, 12
of 1349 contents, lay as they fell. Two of them are under 1 MB: one part of
90 s set the time of each of the two slow tests of small files, not their
135 imports.

The first deal, into 24 tests and 6 slow ones (the numbers now are below):

- `tools/cli/sldprt-corpus-times.txt` listed the parts of 5 s or more (84)
  by content id, with their bytes and seconds. `sldprt-corpus-deal.cmake`
  deals them, the longest first, each to the test with the least so far;
  the short parts go in turn. Each `sldprt.corpus.*` test so had 84 to
  110 s of imports, the longest of 56 s.
- The 12 parts of 60 s or more were `sldprt.corpus_slow.1` to `.6`, two
  each, in the `twice-daily` category, until they were made faster (the
  section on mitcad#6195 at the end). No part is left out.
- A test reads the bytes of only the files whose size another file or a
  listed part has (to find the copies) and of its own parts, not the whole
  corpus.
- Each test prints its step times: `sldprt corpus: step times: dealt in …
  s, imported in … s (… s of imports), counted in … s`.

Where the 12 parts' time goes (mitcad#6072), from their reports and traces: the walk of
their B-spline faces' loops in the stored body's build (15 to 33 s), the
same walk again in the build of the history's own copy of the body (another
20 to 31 s) and the comparison of the final bodies (20 to 31 s), both read
from the traces of three of them; in one
part of 40 faces, healing's projection of 8 edges onto B-spline surfaces,
twice (56 and 60 s).

**Dealt again after mitcad#6072.** With that merged the listed times were
several times too long (the 12 slow parts took 9 to 44 s instead of 74 to
124 s), and two parts of 21 and 23 s were not listed, one of them in
`sldprt.corpus.20`: it had the most, 89 s of imports, and took 105 s on a
node. The others had 38 to 80 s and took mostly 21 to 60 s, but on the
check's own machine with all its cores busy 1.5 to 1.8 times their
imports' time: so five of the six that went over 100 s once (102 to
130 s; the sixth's load is not in the history). Three at once took 188 to
204 s there beside a full check.

- The times are the medians of up to five samples a part, so that one busy
  run does not set them; the parts of 3 s or more are listed (100).
- 48 tests instead of 24 (`SLDPRT_CORPUS_TESTS` in `sldprt-corpus-deal.cmake`),
  of 24 to 40 s of imports each, the longest of 29 s: at twice its
  imports' time a test is still under 100 s.
- A slow part is one of 30 s or more. Four are left, `sldprt.corpus_slow.1`
  and `.2`: three of the 12 and one of 33 s that was in `sldprt.corpus.6`.
  The nine others are in `sldprt.corpus.*` again, in every bundle check
  that runs the corpus. No part is left out.

## The slow parts' stored bodies and final comparison (mitcad#6072)

Twelve parts of the corpus took 74 to 124 s each. Three steps took nearly
all of it, read from their reports and traces:

- **The walk of the free-form faces' loops, and healing's projections**: 20
  to 60 s a body. From the code, each point of an edge along a knot line of
  a surface that counts as C0 took a search of the whole surface. A point
  is now looked for near the one before it first (OCCT port patch 6072),
  and a loop's first point from the surface's nearest poles. Each body's
  `build_steps` count the searches left, by their reason.
- **The history's own copy of the body**: its faces are mostly the stored
  body's, and were walked again. The builds of a part share the walks
  (`brep::WalkedFaces`, `BodyWalks` in the bridge): a face whose data and
  built edges are the same takes copies of the curves. `build_steps` say how
  many ("... of the walked curves from the same faces walked before"). A
  body healed again within one build takes them too.
- **The comparison of the final bodies**: 17 to 32 s, none of it spent on
  distances. The areas of all faces, which only share the sample points
  out, were integrated exactly and one face after another (5 to 11 s a
  body, two surfaces of some 47 x 100 spans taking most of it); that used
  up the comparison's time limit, so that no point was measured. Then both
  volumes were integrated (5 to 8 s), which the import had already, and
  before it every face's area once more, to count the faces (some 4 s).
  The areas are now taken with few points a span and on all cores
  (`analysis::sampling_areas`), the volumes left out
  (`CompareOptions::volumes`) and the faces counted from the signatures. The
  points are so measured within the limit: a body of the stored measures
  can have a deviation in the report where it had none.

## The way an offset's chains run, and trimmed splines off their curve (mitcad#6101)

**The profile data.** After an offset's loop data comes its profile data
(`sgPGMProfileData_c`), which `offset_loop::profile` reads: a count of
loops; per loop its first and last id, a count of edges, and per edge a
word, with a section handle on a spline; last the distance again. On all
560 offsets with loop data in the private corpus and NIST's models it is
laid out so, and its edges are as many as the loop data's count. It tells:

- **Which curves make a chain:** each loop is one chain, its edges in the
  order the loop runs, each a spline or not.
- **Which way it runs:** the bits `0x480` of an edge's word on a curve run
  as it is kept (a record's start to its end, an arc counter-clockwise),
  `0x900` on one run against it, `0x20` on an open loop's last edge.
- **The side:** the distance after the edges is signed against the loop's
  run: negative to the left, positive to the right; on a closed loop
  positive outside, negative inside. The distance before the points has
  the other sign on 32 offsets, which is why mitcad#5539 found it to
  disagree with the side.
- **The source:** with the side known, of two chains at the distance one
  is the source. Where the stored points lie on splines, the first one is
  the source's and the second the result's, the other way round than
  elsewhere: the line between them is exactly square to the first one's
  curve (on 294 of 295), and the second one's curve is the file's approximation of an
  offset. The reader took 249 of its 434 offsets the wrong way round, all
  with splines: the bar's own edge as computed from the curve inside it.

**Several chains.** A bar's side is at the distance from the chain outside
it and from the one inside it. The run and the sign leave two ways for the
second side: from the side inwards, or from the outer chain back to the
side. The records tell them apart: the results' numbers are higher than
their sources' (`Sketch::numbers`; not on 53 offsets of four parts, so it
only chooses between ways). The chains of the other loops may be parts of
longer outlines (a bar's side closed by lines drawn later). Of the ways
left, one whose results' ends are square to the sources' ends is taken
before one the sketch trimmed later, and whole chains before parts.

An offset is now told from another by its sources and its results together
(`dims::offset_key`): the two offsets of a bar's sides have the same
sources and distance, and the second was taken for the first given twice.

**The counts** (study scripts over the feature streams, not kept): of the
560 offsets 539 are named, 434 before, none fewer. Of the 21 left out, 20
have a stored point on no curve read, and one of 12 sources has a chain of
11 in the sketch.

**Trimmed splines off their curve.** 30 splines in 15 parts have an end
0.1 mm or more off their record's curve (mitcad#5539 counted 44: 16 of
them were read with the wrong points by its study, and 2 were missed). The
cause is in the files: the curve was computed anew after the spline was
trimmed, and the trim was not. After its control points a spline record
keeps a u32 2 and the two parameters it is trimmed at. In these 30 the
parameters are the same in parts whose curves differ (0.01830 and 0.97986
on bars 949 and 877 mm long, the curves of 19 and 18 control points), and
the ends are where the lines that meet them end. In one group of three
parts six sibling parts keep the same parameter with its end on the curve
(within 5 µm); in the three the end was moved 27 or 66 mm past it. The
file's points and its curve do not agree, and nothing in it says which one
the sketch means, so these splines stay out: read as the curve, they would
not meet the lines at their ends, and read to the points they would not be
the file's curve.

Tests: `offset_loop::profile_tests` on bytes of corpus parts: the profile
data's layout (`an_offset_s_profile_data`),
a bar's sides offset by 14 mm both ways (`a_bar_s_sides_offset_both_ways`),
a line's offsets to both sides (`the_second_distance_tells_the_side`) and a
trimmed result beside its copy (`a_result_trimmed_after_the_offset`); the tests of
`offset_loop::tests` keep their profile data now, and the two offsets of a
spline come in the right way round.

## Fillets, chamfers and shells of parts saved in 2006 (mitcad#5923)

The reporter's parts of GitHub #1840 (`_MO_VERSION_3100`, their trees in
their model streams, the section of mitcad#5441 above): the block of
GitHub #1657 with its four upright edges rounded 10 mm, the loop of its
front face's edges rounded 2 mm, the loop of its back face's edges
chamfered 2 mm at 45°, then a sketch and a cut 10 mm deep; the same block
shelled 2 mm inwards with its back face open; and a sheet metal part with
a base flange and a sketched bend. Their fillets and chamfer were read,
their sizes and feature ids too, but two steps failed, and either one
kept the history from being replayed (the stored bodies came in alone):

- **The face records of a part of 2006** keep two zero words between an
  entry's stamp and its place, which the stored faces' ids do not keep
  (`faces::older_place`): a side face of the block's extrusion is `0, 0,
  1` in the records and `…, 0, 1` in its id, its back face `0, 0, 0, 0`
  and `…, 0, 0, 0`. No record named a stored face, so the shell's removed
  face was "not on the stored bodies". In a model stream the two words
  are skipped where they are there and more follows before the next entry
  (a model stream without them reads as before). The shell's removed face
  now names the two pieces its rest left on the stored body (the rim
  round the opening and round the hole), both on the back face: the
  replay removes that face once (`ShellFeature` in
  `core/import-replay/src/ops.rs`).
- **A straight fillet ending on a torus of its own chain**: the 2 mm
  fillet's straight edges ran into the circles the 10 mm fillet left,
  tangent to them, and its faces end on its own tori there. The edge's end
  was read only on a plane, a cylinder or a cone (`edges::end_on`); now
  also on a torus: where the edge's line meets the cylinder beside the
  torus about its axis, the circle the torus rounded (`edges::torus_end`).
  The fillet's four arcs were found before (`circle_rim`), its four lines
  were not.
- **The sheet metal part's base flange and sketched bend** were not
  translated (mitcad#6212, the section below): it is a part of its own, with
  none of the blends.

The fillets and the chamfer resolve against the stored bodies as other
parts' do: by the faces their feature ids name and the planes and
cylinders round them, an end that a later feature cut back read on the
earlier faces beyond it (the 10 mm fillet's ends at the 2 mm fillet's tori
and the chamfer's cones). The shell's side comes from its inner walls.

Tests: the unit
tests `records_of_a_part_of_2006_name_faces_without_the_zero_words`,
`a_fillet_of_a_chain_ends_where_its_line_meets_the_torus_s_cylinder` and
`a_sketched_bend_is_listed_as_not_translated_with_its_bend` (on a body no
base flange made), and the cli
test `cli.sldprt_history_older_blends` (the first block replayed and
kept; each radius and the chamfer's distance and angle edited on its own
and undone, back to the imported volume, and one edit saved and reopened).

The shelled block replays too (mitcad#6107; the same cli test: its stored
volume, the wall and the 2 mm fillet under it edited on their own and
undone, the wall's edit saved and reopened). Its body before the shell was
right, and so was the wall the geometry kernel built of it. In a 2 mm wall
the 2 mm fillet closes up to its centre line, and measuring how far the wall
is from such a fillet, for the shell's notes, raised an error of the
geometry kernel's without a message: the shell was refused as "the geometry
kernel's offset raised an error without a message", and the block's stored
body came in alone. Port patch 6107 gives that distance (`geometry.port.6107`,
`geometry.shell_rounding_closing_up_at_a_corner`).

## Sketched bends of a plate (mitcad#6212)

The reporter's sheet metal part of 2006 (GitHub #1840, the section above): a
base flange of 100 x 20 mm, 1.5 mm thick, then a sketched bend
(`moSM3dBend_c`, its bend `moOneBend_c` right after it) of 90 degrees along a
line drawn obliquely across the plate's top. Its history was not replayed.

- **The flange's thickness** was not read because the later bend renames
  faces: every face the bend moves, and one side of the sheet that stays flat
  (here the underside), carries the bend's `kind, id, stamp, 0` and then the
  flange's own name (`55, 67, ..., 0, 40, 33, ..., 0, 0, 0`). Only the other
  side was still named by the flange alone, so the plate showed one side. The
  two zero words of the 2006 face records (`faces::older_place`) have no part
  in it: the flange's stored faces are named as newer parts' are. Where the
  faces the flange alone names show one side only, `sheet::plate` now also
  takes those made from its faces (`sheet::made_from`).
- **The bend** (`sheet::sketched_bend`) is MitCad's Fold (`sheet_fold`, a
  `fold` sheet item, `core/import/SCHEMA.md`, *Sheet metal*) along the one
  line of the sketch before it. The file's own values: the inside radius
  (`D1`, 10 mm), the angle (`D4`, 90 degrees) and the K-factor (`D2`, 0.78,
  given to the fold only where the sheet's rules have another). They are held
  to the stored bodies: the bend's cylinders of that radius and the thickness
  more about one axis along the line, that radius off the plate; the wall at
  that angle. Read from the stored faces: the side of the plate it turns
  towards (its axis's side), the side of the line that stays (where the flat
  sheet lies from the bend) and where the bend lies against its line, from
  the distance between the line and the bend's first tangent line. In this
  part that is 8.773 mm, half of the 17.546 mm the bend develops to with its
  K-factor: centred on the line (`bend_line`). At a setback to the outer or
  inner virtual sharp it is `inside` or `outside`, at none `edge` (no file
  seen has these).

Not translated, each with a note saying so: a sketched bend of several bends
or lines, one on a sheet no base flange of a closed profile made (a contour's
wall, a converted body), one whose flat sheet lies on both sides of the bend
on the stored bodies, and one whose values the stored bodies do not show. The
file's own word for the bend's position is not decoded (one part has one).
The three edges of the plate converted into the bend line's sketch are not
read, as in every sketch kept in a model stream: the line stays where the
file has it, without its distances from those edges.

Tests: the unit tests
`sheet::tests::a_sketched_bend_of_a_plate` and
`a_sketched_bend_the_stored_bodies_do_not_show`, the replay's
`a_fold_s_fixed_side_direction_and_position` (`core/import-sheet`), and
`cli.sldprt_history_older_blends` (replayed to the stored body, the angle
edited and undone, and the edit saved and reopened).

## The slow parts back among the others (mitcad#6195)

With the shared walks, the searches near the point before and the faster
comparison (mitcad#6072) the twelve parts of a minute or more import in 7
to 44 s in the bundle checks. The seconds of the longer of two runs, before
(as mitcad#6059 listed them) and with it:

| Part | Before | Now | Part | Before | Now |
|---|---|---|---|---|---|
| `6964a602` | 124 | 33 | `6fbfbe11` | 92 | 7 |
| `7ab8bfab` | 122 | 41 | `69c703b0` | 90 | 9 |
| `1a217dde` | 120 | 15 | `1fac8dc1` | 87 | 12 |
| `e5cf1cce` | 106 | 26 | `8b923c54` | 81 | 7 |
| `667474d2` | 99 | 43 | `d343be31` | 77 | 21 |
| `62ec7621` | 97 | 14 | `964c2694` | 74 | 7 |

The walk of the loops, 15 to 33 s in the parts it slowed, takes at most
0.6 s, and 2.7 s in `62ec7621`, of 3435 curves. What is left:

- `6964a602`: healing's two passes, 14.5 and 13.1 s (53.7 and 52.5 s
  before). 4072 of its 4098 searches of a whole surface follow a Newton
  step that failed with no point near the one before.
- `7ab8bfab` and `667474d2`: the history, 34 to 39 s; the stored body takes
  3 s.

So no part is a minute or more. mitcad#6059 dealt the same parts again at
the same time, by newer times and with a lower bar: a slow part is one of
30 s or more, four are left, in `sldprt.corpus_slow.1` and `.2`, and the
others are dealt to 48 `sldprt.corpus.*` tests ([The corpus dealt by its
parts' times](#the-corpus-dealt-by-its-parts-times-mitcad6059)); that
dealing stands. From this ticket: the number of slow tests follows the
times file (`sldprt_corpus_slow_tests`), two parts each at most and none
without a slow part, and their two lines in `tools/test-categories.tsv` are
there only with a slow part.

## What the history reads since mitcad#6526

Each module's own docs give the bytes and how many parts they were seen in.

- **Extrusions** (`history::extents`): both sides of each kind (blind,
  through all, up to the next face, up to a face), the drafts of both sides
  (`D3`, `D4`; which way they lean is read from the stored walls), a start
  off the sketch (`D19`) and a direction of their own (`_direction` in the
  dump). Where none of its drafted walls is stored any more, the draft's own
  angle dimension tells which way it leans. Both ways, the dump's first side
  is the one along the sketch's normal, whichever is the file's first. An
  extrusion up to a face that a later feature took away goes up to
  the face the earlier extrusion made there (`history::made_faces`: its
  place among its feature's faces names the sketch line it came from).
- **Thin cuts** (`history::thin`) follow the open chains they list, several
  of them too, each in its direction. Where only one of a wall's two sides is
  stored, that face's own side tells which side of the line the wall lies on.
  One that lists regions besides follows the whole sketch. A chooser keeps
  the contours picked before its last choice in arrays of their own after it:
  the first array is the choice.
- **Cuts** leave the drawn curves that bound no area (`thin::loose_curves`:
  open ones meeting the others at fewer than two points) out of their loop,
  whose even-odd count they would turn round, and choose their regions by the
  stored bodies among all the sketch's (CTC 2's Cut-Extrude8: two lines
  crossing below a slot).
- **Cuts along an open profile** (`history::open_cut`) take everything on one
  side of its lines. Where the cut names the bodies it cuts, the profile is
  written closed: its ends run on along their lines to a square twice as far
  out as anything of the part, and along it on the side the cut emptied; the
  closing lines join the dump's sketch. A wall's name ends in the segment id
  of its line and the wall faces the emptied side *(NIST's eleven models: 111
  of 113 walls so named lie along their line, the other two a drafted one and
  a thin cut's)*, so the side is read. Closed by the outline of the face its
  sketch lies on, FTC 7's Cut-Extrude3 left slivers of its pad, which widens
  upwards past that outline: the face is the plate's, which the cut leaves
  alone. A cut that names no bodies keeps the face's outline, as before.
- **Sketches**: ellipses and arcs of them as themselves. Of two sketches
  before an extrusion whose walls on the stored bodies tell neither, it takes
  the one the next extrusion has an instance of (`design::owed_sketch`). The
  last outline
  list of a sketch's first use counts where the first is stale
  (`_profile_listed_last`); a list is also stale where one of the cut's own
  walls lies in a region it leaves out; a region the stored bodies keep whole
  across one of the cut's own walls was not cut; a later addition's own list
  explains
  the material in the regions it names (`core/import-replay`,
  `features/listed_regions.rs`).
- **Bodies** (`history::bodies`): after its stamp, each feature that makes,
  changes or joins bodies lists the bodies as it left them and those it took,
  and the ids of the first; a changed body has a new number, so the lists
  lead back to the feature that began it. They tell whether an addition made
  a body of its own, which bodies a cut cuts where it leaves others alone
  (`participantBodies`), which bodies a mirror copies (a pair of ids for each
  copy) and whether the copies stay apart, and which a combine joins. *(NIST's
  FTC 7: a corner pad of its own, cut through all both ways without the plate
  under it, mirrored twice and only then joined to the plate. 5,276 lists in
  1,576 of the corpus' parts, 69 of which name a body no list read before
  them made.)* The lists of a pattern, of an addition of several bodies and
  of an imported body are read but lead no further.
- **Fillets**: a radius that runs along its edges (`edges::variable`), and a
  note where some of a fillet's own faces give no edge. Edges between drafted
  walls run to the corners they met in, also where a rolling-ball blend runs
  round a blend of the same feature (`corners::round_own_blend`) or a later
  feature cut the blend back. A blend that runs all the way round (a drafted
  boss's foot) gives a closed edge with its curve (`_f3d.closed_curve`), by
  which the replay finds it wherever its own starts. A fillet wider than the
  wall beside its edge takes the edge from the wall's sketch line
  (`edges::Swallowed`). A wall that a later split line cut into pieces is the
  one wall it was when the fillet was made (`edges::split`), and a wall a
  later pocket's notch leaves in two pieces of the blend's edge is one side.
  An edge that ran into a corner rounded before with a radius that runs along
  its edge (a B-spline surface) ends where that surface's border crosses it
  (`corners::line_on_border`). Where a later feature's face cut back two of a
  fillet's blends at their joint and touches no flat face there, both edges
  end in the corner they met in (`corners::past_later_blend`; FTC 7's Fillet1
  under its Fillet2), also where the blend's own end, cut slanting, lies past
  it. A curved edge that ended at a face touching one of its sides (the seam
  below an upright edge rounded before) ends where the line they touch along
  meets the other side (`corners::touching`; FTC 7's Fillet2).
- **Chamfers** of edges that meet in a corner: each edge runs to the corner,
  not to where the next strip cuts it.
- **Drafts** of faces that are neither flat nor round (an ellipse's walls):
  the face by a point on it before the draft.
- **Holes** into a bore come in To Next
  ([its reference](../model-api/src/reference/holes-machine-elements.md#holes-to-the-next-space)).
  A blind hole that was cut deeper than its size and left no drill point went
  through: it ends flat where it was cut to.
- **Split lines** and **surface offsets** of curved faces, **ribs** on one
  side of their sketch (`history::on_faces`, `history::dressup`). Where a
  split line's sketch could lie either way round on its face, it lies so that
  its lines run along the edges the split made (`on_faces::split_steps`; FTC
  8: the two ways put its band on opposite halves of the wall).
- **Texts** whose format gives no height and whose pen stands above their
  letters are as high as their outline.
- **Many faces.** A replay is kept only where its bodies are the stored ones.
  A body of over 300 faces, whose surfaces an import does not measure
  otherwise, is measured by its points where its volume is not the file's
  within 1e-6 (`Options::compare_many_faces`): CTC 2's bosses are drawn as
  ellipses, and the file keeps their walls as splines up to 0.007 mm inside
  them, 1.5e-6 of the body's volume. A body measured in part agrees only
  where every face had a point measured, or by its volume too.
- **Body moves** (`history::moves`): whether a move copies its body stands in
  its record. The features before a move of the part's one body are read
  against the body as it lay then. A move whose body the stored ones do not
  settle names it by the features that made its face.
- **Deleted bodies** (`history::remove_bodies`): the record names the bodies
  and says whether they go or are the only ones left.
- **Lofts** (`history::lofts`) through sketches, with sketches or 3D sketches
  as guide curves; **3D sketches** (`history::sketch3d`) as paths; a circular
  sweep along a path comes in as a Pipe.
- **Parameters** (`history::equations`): global variables, the names a
  designer gave dimensions, and equations, each taken where it gives the value
  the file keeps.

Not read, with what the file lacks or keeps otherwise:

- A spline of a 3D sketch that keeps only the points it was drawn through:
  the curve between them is not in the file (one loft's guide curves).
- A loft's connectors: the sections' corners are taken in order, and a note
  says so. A loft held to a direction or to its neighbouring faces at an end.
- A body placed by mates in a Move/Copy: its record keeps no transform.
- A turned body that the stored bodies do not show: the record's rotation
  reads two ways, which only a stored body tells apart.
- A split by a surface; a combine that is not a join.

Tests: `core.sldprt` (each module's own tests), the importer's `sldprt_items_6526_tests`,
`sldprt.nist_<model>` (eleven models imported whole, every item parametric).

## The sketch's own table of regions, and the walls of a listed cut (mitcad#6490)

Three corpus parts that replayed on 2026-12-14 no longer did: two bars of one
family (`368a8836`, `a78511df`) and a harvester bar (`013f9b4e`).

**The two bars: the sketch's table read as the cut's list.** A sketch keeps a
table of its regions before the extrusion's chooser: per region a u16 1, the
region's number (a u32 from 100000 on) and the region object. The number's
bytes, `a0 86 01 00`, look like a class tag and a count of 1, so the reader
took the table's first region for a chooser of one region, and the extrusion
takes the first chooser of its span. In the 1,313 corpus parts looked at (a
study script, not kept) 3,789 such numbers, 100000 to 100022, looked like
choosers; each has a u16 1 before it, and none of the 929 real choosers behind
a class tag has (`contours::region_number` tells them). Where a sketch has more than one region, a first use's list was
so mostly one region too short, or another region than the file's. NIST's FTC
10 shows the same: the entry 100000 of Cut-Extrude2's sketch holds one of the
two slots its own list names. mitcad#2930 had read the two as one list that
grew (now `contours::last_list`); without the table no first use of the parts looked
at (1,359 contents) has a last list that holds its first one's regions and
more, while with it 704 of 1,412 had, so that second check finds nothing now.

The bars' tip pocket is split in two by a line of its sketch. Its cut
(timeline item 12) lists both halves; read as one, the check against the
stored bodies (mitcad#5499) accepted it, as the walls of two later slots lie
in the other half and may have emptied it. So the replay cut half the pocket,
the first place it differs from the file, and the 10 mm fillet after it (item
13) lacked an edge at a corner of the other half (`missing_in_replay`). The
check came with mitcad#5499 (2026-12-18); before it the regions the stored
bodies show emptied were taken.

A region box the file lists that fits no region of the sketch is still not
used, but the list is then known to be short, so a later cut no longer excuses
an unlisted region the stored bodies show emptied: the regions are then chosen
by the stored bodies ("a region it lists is not found in the sketch").
The same where the unlisted region shows no material at the tested points but
holds one of the cut's own walls: a bearing mount (`95422818`) whose cut lists
two caps and four corner pieces beside the bore's edge, an edge the sketch does
not draw. Only the caps are regions of the sketch; the corners belong to its
large middle region, nearly all of it the open bore. The cut then took the caps
alone and left the corners standing.

**The harvester bar: a listed cut without walls.** Its cut of the bar's end
(item 8) empties a piece between a slot and a round end, no wall of which is
left on the stored body. Such a piece goes with the cut only where no later
item may have emptied material anywhere. Since mitcad#5199 (2026-12-16) a
later use that takes the regions its file lists (item 12, five 5 mm holes at
the bar's other end) was sent without its walls on the stored bodies, and a
cut without walls may have reached anywhere: the piece stayed, a body of its
own the file does not store. A cut now keeps its walls (`_cut_wall_points`)
also where it takes its listed regions, and the replay reads both
(`LaterRemovals::listed`, `listed_unwalled`).

Counts of this README's earlier sections (the listed regions' census of
mitcad#5499 and mitcad#5733, the boxes of mitcad#5774) were made with the
table's regions read as choosers; a corpus run's `listed-census` files give
the new ones.

Tests: `contours::tests::a_sketch_s_own_table_of_regions_is_no_chooser`;
`tests/read/history_contours.rs`
(`a_cut_that_takes_its_listed_regions_keeps_its_walls`); the replay's
`a_cut_s_listed_regions_must_be_emptied_or_empty_before_it`; and
the rows of the four parts in `tools/cli/sldprt-corpus-expected.txt`, which
hold each to a full replay.

## What the history reads since mitcad#7117

The parts below had their history replaced by the stored bodies. Each entry
names what the reader or the replay missed.

- **A hole on a plane only a later cut's face keeps** (`20c34430`,
  `9c5ca99f`): the hole starts on a cut's floor, and the only stored face on
  that plane belongs to a later cut. The replay looked for a planar face there
  and found none. The hole's plane is now given as a construction plane where
  every stored face on it was made after the hole
  (`design::only_later_faces_on_plane`).
- **Region lists with picked points** (`contours::edge_at`): an edge the user
  picked at a point keeps that point's object where others keep two zero
  bytes, and a group of references of its own before the edge's four. 14 lists
  of the corpus parts read this way now (`8e1fb57a`'s three regions,
  `1a217dde`'s sketches).
- **A list told region by region** (`contours::taken`): a region with an edge
  that names a curve gone from the sketch is told by another of its edges
  (`6f9db4cb`), and a list with a region that no edge tells gives that one by
  its box and the others by their points (`points_and_boxes`, `b837e625`).
  Before, one such region sent the whole list to the boxes, and a box from
  before an edit of the sketch no longer fits.
- **A region that is a piece of one of the sketch's** (`listed_regions` of the
  replay, `0e87834e`): a circle through the corners of the block under it. The
  file lists the segment past the block's side; the sketch alone has the whole
  disc. A box that fits only a piece the face's edges cut from a region now
  selects that piece.
- **Points beside an arc** (the replay's `features`): a sketch region is kept
  as an outline of chords, 5 degrees each, which stray 0.1 mm from an arc of
  105 mm and more. A cut's wall point lies 0.1 mm off its wall, so one beside
  a 237.5 mm arc was looked up in the region outside it, and the cut took the
  whole ring (`387477c6`). Wall points are now looked up in the region's true
  arcs (`fine_loops`). The point that stands for a region whose centre lies
  outside it could fall between an arc and its chord too; a ring from 25 to
  39 mm was then taken for a piece of the disc inside it (`8e1fb57a`).
- **A pattern of a hole drawn in an extrusion** (`pattern::copied_holes`,
  `b837e625`): the user picked the hole's wall, and the pattern copied the
  whole plate. Where every face the stored copies copy is a hole's cylinder of
  the extrusion, and another cylinder of it is copied nowhere, the pattern
  copies the faces.
- **A step's wall between two fillets** (`edges::same_fillet`, `b837e625`): a
  convex and a concave fillet of one feature that meet took the wall between
  them away. Each took the other for a wall that stood before it, and its edge
  was given 10 mm off. The lost wall is the plane tangent to both where they
  meet.
- **A revolution's regions under later additions** (`faces::inner_wall_points`,
  `_own_wall_points`, `28b56c40`): where a later item adds material, the
  stored bodies do not tell which regions a revolution turned, and the first
  one was taken: one of two tubes. The regions beside its own stored walls
  are now taken.
- **A corner a later fillet filled** (the replay's `rounded_corner`,
  `4e112667`): a line across a cut's window cuts off a corner of 0.1 mm2,
  which the stored body has filled again, as the last fillet rounded that
  corner. It counts as the cut's where a later fillet's edge stands at its
  corner and the cut has no wall along the line.
- **An addition inside earlier material** (the replay's
  `beyond_what_was_there`, `387477c6`): the regions of an addition are told by
  the new material up to 6 mm off its sketch. A rib of 95 mm whose first 14 mm
  lie in an earlier web shows none there, and the regions its curves close were
  taken instead, the pocket beside the rib among them. Such an addition is now
  looked at across its own reach (its distance, or up to a face parallel to
  its sketch), and takes the regions with new material.
- **A fillet that rolled over a wall onto a spline** (`edges::RolledOver`,
  `8e1fb57a`): a fillet wider than the wall beside its edge leaves no face of
  the wall. Onto an arc that was read (`Swallowed`); an extruded spline ends
  where the wall began, so that the fillet's face gave no edge at all. The
  sketch line that runs on from the spline's end, tangent to it, to the edge's
  other side gives it.
- **A corner a later fillet rounded away** (the replay's `rounded_corner`,
  `1a217dde`): the same corner in an addition, which a line across its outline
  cuts off: it is the addition's where a later fillet rounded an edge at it.
- **A sketch beside its face** (`design::beside_its_face`, `1a217dde`): a sketch
  on a face may be kept with half a turn in its plane, which counts where more
  of its curves lie on stored walls so. Where as many do either way, the
  face's own frame counts if the whole sketch lies over the stored face in it
  and none of it with the turn.
- **A wall's end rounded in full** (`edges`, `1a217dde`): two fillets of half
  the wall's thickness leave no flat end. The rule that finds their edges
  compared the stored planes' normals, which may face either way, and took
  flat sides only. It now compares the directions in which the fillets touch
  the sides, which may be round.
- **Copies a pattern leaves out** (`pattern::skipped`): the item ids after a
  pattern's counts, one array of (first, second) numbers for a linear pattern
  and one of single numbers for a circular one; an entry past the counts is
  from before they changed. `cba17ad9`'s row of 14 leaves out four. A full
  circular turn whose sense is not known is read only where the left-out set
  is the same both ways.
- **A text with line breaks typed after it** (`text`, `cba17ad9`): they have
  no pen and no outline, and the counts did not agree, so the text was not
  read and its cut took the whole face.

Not solved, with what stops each:

- `1d147441`: its first extrusion's list names a region by a point where the
  stored body has nothing, so the two regions the stored body fills are taken,
  and the counterbored holes then meet no body.
- `387477c6`, `8e1fb57a` and `1a217dde` do not replay in the last check; what
  stopped them is mended (the four rules above from "An addition inside earlier
  material" on), which no check has shown yet. The corpus test prints the
  traces of these and of `1d147441` (`trace` in
  `tools/cli/sldprt-corpus-expected.txt`).
- `5e7e62e4`, `fe965257`: the thicken fills a knit of two imported bodies that
  are closed solids 0.2 µm apart, with no open edge to sew.
- Splits: `9e96bf3b` splits by a surface's faces and holds a boundary surface;
  `d3272676` moves a face no stored body keeps; `faafb2b4` has two drafts
  whose faces lean both ways from their neutral plane.
- 194 region lists were still not read; they are since mitcad#7130 (the last
  section).

Tests: `design::hole_plane_tests`; in `contours`
`a_chooser_reads_edges_with_a_picked_point` and
`regions_are_read_by_their_points_or_their_boxes_each`; in `edges`
`a_plate_s_end_rounded_in_full_by_two_fillets`; in `design`
`a_sketch_beside_its_face_lies_in_the_face_s_own_frame`;
`pattern::left_out_tests`;
`a_pattern_of_one_of_a_holes_cylinders`; in `faces`
`points_inside_a_revolution_s_own_walls`; the replay's
`a_cut_open_rings_point_lies_in_the_ring`,
`a_point_just_inside_a_wide_arc_lies_in_its_region`,
`an_addition_inside_earlier_material_is_looked_at_across_its_reach` and
`a_window_s_corner_a_later_fillet_filled`; the replay's
`listed_regions` tests; `tests/read/history_lists_reported.rs`; and the rows
of the parts in `sldprt-corpus-expected.txt`.

## What the history reads since mitcad#6547

Surface cuts, scales, and trimmed, extended and boundary surfaces. The bytes
are little-endian, lengths in metres; how often each was seen is of the
private corpus.

- **The bodies a record names** (`history::surface_ops::bodies`): a class tag
  (0x8000 or more), `02 00 00`, a u32 (0 a solid, 4 a surface body), the
  body's number twice, and 50 or 51 bytes on (90 in later versions) a face
  record whose first entry is a face of that body. So `fd 8b 02 00 00 04 00
  00 00 87 00 00 00 87 00 00 00` is surface body 135. A list of bodies starts
  with its u16 count, right before the class of its first one. The number
  itself is kept nowhere else that is read, so the dump names the body by the
  items that made the face; where a part has one body of the kind, it is
  that one.
- **Surface cuts** (`moSurfCut_c`, 15 in 8 parts) name the solid, then the
  surface. No field of the record differs with the side that goes. The stored
  bodies tell it: a face the cut made there faces what was taken away, so the
  material just under it is what stayed (`surface_ops::kept_points`). The
  import makes a Split Body by the surface that keeps those pieces.
- **Surface extrusions** (`moExtruRefSurface_c`), which most of the cuts cut
  by: along their sketch's drawn curves, blind or mid-plane, as an extrusion
  of a surface.
- **Scales** (`moScale_c`; one of them with factors of its own along each axis)
  end with a u32 (1 one factor, 0 three), the three factors (f64), a u32
  0, a u16 0 and the u16 count of the bodies they name: `01 00 00 00`, 24
  bytes of factors, `00 00 00 00 00 00 00 00` where the part has one body and
  none is named, `... 01 00` and the body's reference where one is (the record
  that seemed laid out otherwise). No place is among them: a scale is about
  the body's centre of volume, as the sketches of four parts show against
  their stored bodies. The import makes a construction point at the body's
  centre of mass and a Scale about it. The features before a scale by one
  factor are read against the body as it was before it
  (`moves::scaled_back`), its centre measured on the built body
  (`history::design_of_measured`).
- **Trimmed surfaces** (`moTrimRefSurface_c`, 11 in one part) have two lists,
  the surface they trim with and the one or two trimmed, then for each trimmed
  one the piece that stays: `01 00`, a class tag, `01 00 00 00`, the centre of
  the piece's box (three f64), the box's diagonal (f64) and a u32 number. The
  import makes a Trim for each, and takes it only where the piece it keeps
  has that box.
- **Extended surfaces** (`moExtendRefSurface_c`, 2 in 2 parts) list their
  edges, each by its body and the face it bounds; the first dimension (`D1`)
  is how far, the others (one per edge) are 0. The import makes an Extend of
  every free edge where the record lists as many as the surface has.
- **Boundary surfaces** (`moNetBlend_c`, `moNetBlendCut_c`; 5 in 3 parts;
  `history::boundary`): for each of two directions a u16 count and the curves.
  A curve is 16 zero bytes, `00 00 00 00 00 00 f0 3f` (1.0), `00 00 00 00`,
  `01 00 00 00`, a word for how the body leaves it (`ff ff ff ff` freely,
  `02 00 00 00` held to a direction) and a u32, then its sketch (id and
  stamp, 8 zero bytes, `65 00 00 00`) or a group of a sketch's segment ids.
  One between two whole sketches it leaves freely, with no curves across, is
  the body a loft makes of them and comes in as one.

Not read, with what the file lacks:

- A surface cut whose faces are all gone from the stored bodies (two cuts of
  one part, whose later features took them away): nothing left tells its
  side.
- A boundary with curves across its sections, with more than two sections, or
  held to a direction. After the curves above, the points where they are
  joined and the second direction's count, the record ends: it keeps no
  control points, knots or face of the surface between the curves, and that
  surface follows a rule of the program that made it, which no byte tells.
  The one that comes in is the one whose second count is `00 00`.
- An extension of some of a surface's edges only: the record names the faces
  they bound, and a face can bound several free edges. How a surface goes on
  past its edges (its own shape, or straight on) was not found in the record;
  the import continues its own shape and says so.
- A trim with more than one surface, or of surfaces trimming each other; a
  cut of more than one body: none seen.
- A scale with factors of its own along each axis, or one whose body later
  features changed: it comes in, but the features before it are read against
  the stored faces as they are, since the body's centre before it is not in
  the file.
- A surface extrusion with a draft or two sides of their own.

Tests: `core.sldprt` (`history::surface_ops`, `history::boundary`,
`history::surface_ops_tests`: the records as the files lay them out and the
items they become), the importer's `sldprt_surface_ops_6547_tests` (each item
as the feature it becomes).

## The region lists that edges of the face under the sketch close (mitcad#7130)

The file closes a sketch's regions by the edges of the face the sketch lies on
too. A list with such an edge was not read, and its extrusion was chosen by the
stored bodies without a word about the list.

**The bytes.** An edge of a region (`moEdgeRef_c`) counts its pointers: the u32
8 bytes into its body is 5 or 4, a null (two zero bytes) and four references or
the references alone. A reference ends with the segment's id and a zero u32;
one that names no segment (0) has no u32 after it. So an edge of the face, whose
own segment is 0, ends four bytes sooner, and the reader missed the next edge or
the region's box. `contours::plain_edge_at` now reads the pointers one by one,
the object of a point picked on the edge among them (its u32 count of
references or object numbers); only an edge that writes one of its objects in
full, the first of a stream mostly, is still searched for the sketch's id. An
edge ends with 4 or 8 zero bytes, or with 16 bytes that hold a u32 7000.

**The lists.** Of the private corpus' 1,225 lists of regions (each part counted
once, however many copies it has) 1,040 were read before and read the same now;
185 in 168 parts are new. A study script that follows the same rules counted
them; the reader's own counts are in the `listed-census` and `reader-census`
files of a check.

| what stopped the reader | lists | example |
|---|---|---|
| an edge of the face before the region's next edge | 160 | `a6b5a94b`, `e4d1633f` |
| an edge of the face right before the region's box | 12 | `6fc85ebb`, `2e2e4a69` |
| the references of a point picked on such an edge, too | 9 | `331aa5c6`, `0e87834e` |
| the longest tail, with 7000 | 1 | `9e96bf3b` |
| the same in a sketch that holds a picture | 3 | `44c84ed1`, `ca566151` |

Lists of sketches that hold a picture (`bc606895`, `a3fd1b25`, `28cf6a06`,
`48b61562`) were never lost for the picture: its node stands between the
sketch's name and its data, the lists name the sketch's own id, and the reader
passes over the picture. The study that counted them had taken the picture's id.

**What such a region gives.** Its edges along the sketch's curves are kept, the
others left out (`Region::on_face`). It does not read as loops of the sketch
where a curve beside the face's edge names segment 0, nor where all its curves
are closed ones: nothing then tells whether it lies inside them or around them.
It gives the point beside one of its curves and its box both
(`points_and_boxes`: `point`, `centre` and `diagonal`), or its box alone. In the
replay (`listed_regions::piece_told`) the point tells the sketch's region and
the box the piece of it that the face's edges cut out; where the box fits no
piece, it is the whole region with the point.

**No part gets worse by it.** All the new lists are of an extrusion that is the
first to use its sketch, so none is taken as it is: the replay checks each
region against the stored bodies, and a list that disagrees is left for the
choice by the stored bodies, as before, the item's note naming the region and by
how much. 152 of the 168 parts replayed to their stored bodies before; each has
a `replayed` row in `tools/cli/sldprt-corpus-expected.txt`. Five that did not
have a `trace` row, which prints what their lists give.

`9e96bf3b`'s list is read, but its extrusion goes up to a face that no stored
body keeps, and is not translated.

Tests: in `contours`
`a_chooser_reads_edges_of_the_face_with_a_picked_point` and
`a_region_the_face_closes_too_gives_its_point_and_its_box`; the replay's
`a_point_and_a_box_tell_a_region_s_piece`;
`tests/read/history_lists_face_edges.rs`; the rows above.
