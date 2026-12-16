# mitcad-sldprt: the .sldprt and .sldasm reader

`core/sldprt` reads `.sldprt` parts and `.sldasm` assemblies for the
import (mitcad#2929; `core/ffi/src/sldprt_import.rs`, the
[`import_sldprt` command](../model-api/src/commands.md)): the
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
| `write` | Both containers, parts and assemblies, for tests. |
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
(`core/import/SCHEMA.md`); `core/ffi/src/sldprt_history.rs` replays it.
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
the stored bodies come in, though every body then matches the file's.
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
  `tests/read/history_reported.rs` on the reporter's part, under
  `MITCAD_MITCAD_REPORTED`). A node whose class stays unresolved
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
  line's points otherwise stayed open. The plane is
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
  u16 type, 6 zero bytes: type 0 blind, 1 through all, 2 up to the next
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
  not used); 3, up to a vertex, once, is not translated. Blind and
  mid-plane need a depth: an extrusion without one whose end condition
  read blind took a look-alike of the class (an all-zero object), and the
  first object laid out as an end condition that is neither is taken (a
  through-all cut of another tag);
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
  nothing the other way, none lost). A blind cut whose regions the stored
  bodies show emptied alike on both sides of its sketch (the replay's
  `Importer::cut_both_sides`, set where it chooses the regions) is tried
  with its distance both ways first: a second direction is not read (one
  distance stored; 5 turned tool holders cut across, mitcad#2930). A cut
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
  it); the file's own chosen contours
  (`moContourChooser_c`) are not decoded yet. 12 of 22 such sprocket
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
  outline curves). A later use of a shared sketch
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
  An addition (an extrusion or a revolution) whose faces all lie on
  stored bodies holding no face of the additions before it, while some
  stored body holds theirs, made a body of its own (its "merge result"
  off, which is not read): it comes in as a new body (`own_body`; a
  sprocket's jaws, a welder frame's second body). A pattern of a new-body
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
  are left to the replay's candidates.
- **A revolution's regions**: which of its sketch's regions it turns is
  not read. A full turn that makes or adds material takes the regions the
  stored bodies fill: a quarter of each region's points, turned about the
  axis to any of four angles, lie in the final bodies, where no later
  item adds material and no history state settles it (the replay's
  `Importer::revolved_set`; 12 parts, among them tool holders whose ring
  is drawn as a rectangle on the outline's edge, a region of its own,
  mitcad#2930).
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
  second hole took the next cut's sketch). A hole whose centres lie on no stored planar face (drilled
  into a cylinder from a tangent plane) starts on its sketch's plane, as a
  construction plane; its direction there is not read, so the replay tries
  the other way where the first cuts nothing (mitcad#2930). The plane is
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
  feature is not among them). A circular blend whose face borders a face a later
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
  the edge was the circle where the two lines meet. Its side may be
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
  boss beside an imported body, whose "merge result" is not read), the
  history holds its result already and it adds nothing. Newer files
  keep the operation as a u16 eight bytes earlier (`02 00 xx xx`, then
  `xx xx 01 00` and a u32 0 where older files have the operation;
  `combine_operation`): every combine of the corpus and of the owner's
  test set read as operation 0 before, each a join by its stored result
  (an impeller's hub and blades, eleven bodies, one stored body).
  Other operations are not translated yet. Knits of surfaces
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
  takes them as they are (`core/ffi/src/sldprt_history.rs`, a state of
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
  *Sheet metal*): MitCad's sheet rules and Face. The bend radius (the
  thickness), the K-factor (0.5) and the reliefs (round, of the thickness)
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
  towards, `inside`, `outer`. Not read yet: a base flange of a profile
  with arcs or of one line, an edge flange at another angle or position, a plate on both sides of its sketch, and the
  insert-bend features (`moFlattenBends_c`, `moOneBend_c`,
  `moProcessBends_c`).
- **Move Face** (`moMoveFace_c`, `history::dressup::move_faces`): read
  where it moves planar faces of the imported body the history starts
  from, nothing modelled since: its records name the faces, found by
  their ids among the imported body's faces; its first dimension is the
  distance. Each face's stored face (it keeps its id) has to lie on the
  imported face's plane moved by the distance along that face's normal,
  one way or the other (within 0.01 mm), and every face moved the same:
  the motion is that translation. A turning move (an angle as its first
  dimension, the stored face turned) or one along another direction is
  not read.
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
- **Thin extrusions** (`history::thin`, `moExtruThin_c` and
  `moCutThin_c`, both with the adding code): an extrusion's depth and end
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
  (`_f3d.edge_points`), its transform as a 4×4 matrix (cm), and `_copy`,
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
and the replay's `items` (each with `index`, `type`, `outcome`,
`seconds` and `evaluated_seconds`, its definitions' part of its time).
The ctests `sldprt.corpus.*` print it for every part of 120 s or more
(`sldprt corpus: slow part <content id>: …`), so each bundle check names
a slow part's slow step without a run of its own.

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
`read::history_nist` reads NIST FTC 9's LPattern1, LPattern2 and CirPattern1
with the holes they copy (from `MITCAD_SLDPRT_NIST`, else the folder
`sldprt-nist` beside each `MITCAD_SLDPRT_CORPUS` folder; skipped
without). `read::reading_time` reads the bodies of each of three corpus parts of many
blends, whose exact intersections took minutes to read (mitcad#4516),
within its own limit on the reading thread's processor time, one test
each (mitcad#4610; processor time since mitcad#4671: the wall time of a
loaded check slot counts its waits for a processor too), and prints both
times and the speed-up against the time before (found by content id; skipped
without `MITCAD_SLDPRT_CORPUS`). Each of the three runs as a ctest of its
own, `core.sldprt.reading_time_1` to `_3` (the rest of the crate's tests in
`core.sldprt.rest`), so that every check's log shows each part's time on
its own line, where the crate's single ctest showed only their sum with
everything else (mitcad#4693).
The limits, 225 s, 225 s and 25 s of processor time, leave room for a
fully loaded check, where the read itself runs about 2.3 times slower
than in a lighter one (two threads on every core, a lower clock;
mitcad#4671): 1.7 to 2.8 times the worst wall times of twelve bundle checks
after it, 112 s, 81 s and 14.2 s (most of them 55-65 s, 51-60 s and
4-5 s; mitcad#4693). After round 4 of mitcad#4693 the checks recorded
processor times of 56-69 s, 52-70 s and 3.1-7.4 s on cluster nodes (up to
88 s, 92 s and 9 s on the main host): the limits stay.

The feature history (`history::tests`, `history::edges`,
`history::mirror`): fillets and chamfers on circular edges of a shaft's
end, mirrors of features by their own indices about an origin plane and
an offset plane (and one whose copied feature is not told). On single
corpus parts (`sldprt.history_files`, found by content id; skipped
without `MITCAD_SLDPRT_CORPUS`): a fillet and a chamfer on circular edges
and a mirror of features whose histories give the stored bodies.

The mates (mitcad#2930): a written list read back (kinds declared, by
default name and by tag; placements; planes and axes), and the corpus
test `mates_corpus` (coincident mates' planes agree).
