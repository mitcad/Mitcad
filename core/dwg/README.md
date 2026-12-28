# mitcad-dwg

Reader for `.dwg` drawings, R13 to R2018, for the import of their 3D
content (mitcad#453), and a writer of 2D drawings in R2000 for the drawing
export ([Writer](#writer), mitcad#728). No geometry: the bodies are built
by the import (`core/ffi-imports/src/dwg_import.rs`, the `import_dwg` command,
`mitcad-cli import-dwg`).

The format knowledge comes from the *Open Design Specification for .dwg
files* (Open Design Alliance, version 5.4.1), a published description of
the format. No other reader's code is used. Where the specification is
unclear or its chapters disagree, the reader's choice is noted below.

## What real drawings showed

The trial corpus (`MITCAD_DWG_CORPUS`: eight drawings of R2000, R2004,
R2013 and R2018 with 3D solids, blocks and inserts) confirmed the R2004
compression and copy offsets, the page and section maps, the object map,
the R2010+ handle streams and string streams, the header variables, the
classes and the B-rep record's masking, and corrected these points, each
with a test that writes the layout found field by field:

- **No links bit from R2004:** the common entity data has the bit for the
  previous and next links only up to R2000 (the specification lists it as
  "always 1" from R2004; drawings have no such bit).
- **No xref index from R2007:** a table entry (layer, block header) has
  its 64-flag and xref dependency bits, but no xref index between them
  (seen in R2013 and R2018; R2007 and R2010 assumed the same).
- **Data storage records:** a data segment's record headers lie at their
  local offsets after the segment's header; the records start at the
  header's object data alignment offset (in 16 bytes).
- **The text form of R2000 drawings is version 400:** no end marker, and
  the topology lacks fields the later layout has (edge parameters, a
  vertex's end integer, a coedge's integer before its pcurve); an edge's
  parameters are then where its vertices lie on its curve
  (`mitcad_asm::convert::project_on_curve`).
- **The binary form of R2004 drawings is ASM 208** (the older magic): its
  vertices have no end integer either.
- **Extents never computed** are stored empty (minimum 1e20, maximum
  -1e20).
- **Surface curves without their approximation** (mitcad#589, an R2007
  drawing of ASM 21200): `par_int_cur` and `blend_int_cur` records in
  the summary form keep only the knots and fit tolerance of their
  approximation, then their support surfaces and parameter curves. The
  ASM reader (`mitcad_asm::asm::geom`, `IntGeom::OnSurface`) takes such a
  curve as its support along its parameter curve. Rolling-ball blend
  surfaces (`rb_blend_spl_sur`) in the summary form, or stored with no
  approximation at all, are made from their definition (mitcad#621): the
  ball of the offset's radius whose centre runs along the slice curve
  touching both supports (surfaces, or an edge's curve), walked by OCCT's
  blend machinery and approximated to a B-spline
  (`geometry/src/blend_surfaces.cpp`); the curves on such a blend are the
  blend along their parameter curves. So are blends stored with an
  approximation farther off than the import's tolerance (mitcad#622: fit
  tolerances of 0.0043 in, a tenth of a millimetre, left the boundary of a
  blend face round a whole rim open), with their contact curves
  (`blend_int_cur`) as the blend along their parameter curves. Where such
  a blend cannot be made (OCCT's walk fails, or its radius varies), the
  file's approximation stays its surface, as before, and the import report
  says so with a warning per face: the 3DSOLID and body, the face record,
  the approximation's fit tolerance in mm and why. Since mitcad#639 (a
  ball rolling on a circular rim level with its centre, slices starting a
  few micrometres off the ball's centre, a ball rolled once round a blend
  of its own) no blend of the sample drawings keeps its approximation.

The R2007 container and compression were met later, in drawings of user
reports (mitcad#563, mitcad#589). Not met in the trial drawings, so still
as the specification reads: the BLL width, entity colours with RGB
or colour book flags, `MESH` entities, polyface and polygon meshes,
surfaces, and the text form of R2004-R2010 drawings.


The 2D sample drawings of `mitcad_testfiles/dwg/samples/` (R2007, R2010
and R2018; mitcad#4752, mitcad#5130), read byte by byte, checked the 2D
annotation objects' layouts and corrected these:

- **Multileader styles of R2007** have the text angle type (175) and the
  always-left-align bit (297) already; the attachment directions (271 to
  273) come with R2010. Multileaders of R2007 read as the decoder had them
  (36 of them); none of R2010 or later was in the samples. A
  multileader's data of its own scale starts with its leaders: it has no
  handle of a scale and none of the flags of a context data object,
  though the specification says it inherits them (mitcad#6522: after the
  common data the first handle of each of the 36 is its content's text
  style or block, the next its style's; none is a scale's).
- **Annotative context data objects** have one bit after their version
  (the default flag, DXF 290), where the specification lists two: the
  R2018 sample's eleven texts end at their data's end with one and past
  it with two (mitcad#6522).
- **The class records of multileader styles** have the version of the
  program that saved the file, not of the file's format: (29, 2) and
  (29, 37) in R2010, (31, 125) in R2013, (33, 155), (33, 197) and
  (27, 25) in R2018, (33, 228) in a file of R2007 saved by a later
  program. In the one drawing with multileaders their class has the
  style's version. So that version does not tell a layout (mitcad#6522;
  whether a strict reader looks at it is not known).
- **Tables of R2007** store each cell's text as a typed value after the
  cell's overrides (a BL before it, then the value's flags, type, data,
  unit type, format and the text shown; a field's cell stores no data and
  no text), with no text of its own; a cell's override of its alignment
  is a BS (the specification says RS, six bits longer for the samples'
  values); each text cell has one handle after the table's block and
  style, its field object's. All four tables read to their data's end.
  They hold one override each, an alignment's: a cell's fill, colors,
  text style, text height and borders and the whole table's overrides are
  written as the specification gives them, in R2007 too, unchecked
  against a drawing (mitcad#6522).
  Their proxy graphics are a transform, texts and polylines.
- **Table styles of R2010 on** are cell styles: a version byte, the
  description, flags, a template, the table's own cell style (its margins
  the style's), then the title's, header's and data's, each with its
  background (the color method 0xC8 for none), content format (text
  style, height, alignment, color), margins and borders by edge. All 16
  read to their data's end; those of R2007 read as the specification has
  them.
- No sample has a table of R2010 or later, nor does one of R2007 keep a
  table content beside its table (looked for in the 2D and 3D samples of
  R2004 to R2018, mitcad#6522): that layout (a table content)
  is read as the specification gives it, not yet checked against a
  drawing. The specification does not list the block reference's part
  (place, scale, rotation, the block's handle) there, as it does up to
  R2007; the writer and the reader have it. A probe has the table without
  it (below). Read and written so since mitcad#4877: a cell's own overrides
  of its style (a cell style, before its style's id) and the formatted
  table data's (before the merged ranges), the short of 38 after the
  content, and at least one row range (the table at its place, from its
  first row to its last); R2010's bit after the unknown long is true.
- **Multileader styles of R2010 on** hold the top attachment before the
  bottom one, as the specification orders them; a style of R2007 is laid
  out in the new format (its text angle type and always-left alignment)
  only with the extended data of the application `ACAD_MLEADERVER`
  (1070: 2), which the writer gives it, making the application when the
  drawing has none (mitcad#4877).
- **Leaders** end with the fields the specification gives after the hook
  line and the arrowhead (from R2000 a short and two bits; up to R14 the
  arrow's type and size and more); the writer wrote none of them before
  mitcad#4877, and the reader reads past them where they read.
- **Fields (`FIELD`) and the field list (`FIELDLIST`)** of R2007 and
  R2013 (mitcad#5155) were read byte by byte from `dwg/samples/a/`'s
  `blocks_and_tables_-_imperial.dwg` (142 fields), `-_metric.dwg` (162)
  and `architectural_-_annotation_scaling_and_multileaders.dwg` (66), all
  R2007, and `dwg/eurotruss/BLK-31.dwg` (3, R2013): every one reads to
  its data's end with no string left and less than a byte of handles. A
  field: its evaluator (TV), code (TV), child fields (BL, a hard owner
  handle each), objects (BL, a handle each), no format string (from
  R2007), its evaluation option, filing option, state and evaluation
  status flags and evaluation error code (BL each; 63, 0 in every
  sample), error message (TV, always empty), its value, its value's text
  (TV) and that text's length (BL), its data sets (BL, each a key, TV,
  and a value). A typed value: flags and type (BL each), its data unless
  the flags' first bit is set (types 0 and 1 a BL, 2 a BD, 4 a byte
  count, BL, and UTF-16 bytes ending in a zero in the data stream, not a
  TV; 8 the same count and bytes; 64 a handle from the handle stream
  where it stands), unit type (BL), format (TV) and the text shown (TV).
  The samples' values are of the types 0, 1, 2, 4, 8 and 64 only; 16, 32,
  128 and 512 are read as the specification gives them, unchecked, and a
  result buffer (256), whose layout the specification does not give, as
  a buffer: its byte count and bytes (mitcad#4877). A field list: its count (BL), a bit
  (clear in all four) and a soft pointer per field. The evaluators were
  `_text`, `AcExpr`, `AcObjProp`, `AcObjProp.16.2`, `AcSm` and `AcVar`.
  No sample of R2004 has a field: fields of R2004 are read in the
  specification's layout (mitcad#4877), unchecked against a drawing: a
  format string (TV, DXF 4) after the objects, and typed values of their
  data type (BL) and data only (a string as a TV); a field or list that
  does not read so is kept as stored.
- **What a field shows:** a text field (`_text`) holds no value: its code
  (`%<\_FldIdx 0>%`, `%<\_FldIdx 0>%-%<\_FldIdx 1>%`) names its
  children, and its text is the code with each child's value text put
  in. The R2007 tables' field cells (the last column of the four tables,
  7 or 8 rows each: `AcExpr` fields such as `\AcExpr (G3*H3)` shown as
  `$378.00`) store no text; their fields are also the cells' MTEXT's in
  the table's block (its extension dictionary's `ACAD_FIELD`). Texts,
  multiline texts and attributes whose fields have a value (155 in the
  three R2007 samples) already store that value's text as their own; only
  attribute definitions whose fields have none keep their default.

## Versions and containers

| Version | Id | Container |
|---|---|---|
| R13, R14, R2000 | `AC1012`, `AC1014`, `AC1015` | Section locators after the version; header variables, classes and the object map at absolute addresses; objects at the absolute addresses the map gives (`container::read_r13`) |
| R2004, R2010, R2013, R2018 | `AC1018`, `AC1024`, `AC1027`, `AC1032` | The masked file header data at 0x80 (XOR with the generated sequence), the page map and the section map (system pages), data sections in pages with masked 32-byte headers, each compressed (`lz`) |
| R2007 | `AC1021` | The file header at 0x80 and the system pages Reed-Solomon coded (255, 239) and interleaved, data pages (255, 251), the R2007 compression (`r2007`) |

Releases before R13 and drawings saved with a password (encrypted data)
are refused with a message.

- **Reed-Solomon (R2007):** the code is systematic, so the reader takes
  the data bytes and ignores the parity (it corrects no errors). Found on
  the format's own drawings (`r2007::Code`): byte i of a code word is the
  coefficient of x^i, the data first and the parity after it, the word
  vanishing at α^1 to α^(255 - k), α = x; the file header and the system
  pages over GF(256) of 0x169 (16 parity bytes), the data pages over
  GF(256) of 0x11d (4 parity bytes).
- **The R2007 file** as the format's own drawings have it: the file
  header's data (0x110 bytes, compressed) after 0x20 bytes (a CRC, a
  key, the compressed data's CRC, its size), the whole repeated as many
  times as three code words hold, the rest of the 0x400 bytes and of the
  pages' unused room filled with bytes that differ from file to file; a
  copy of those 0x400 bytes at the end. The page map and its copy at the
  pages' start, the section map and its copy after the data pages; a
  system page has room for twice its data uncompressed (at least four
  code words) and its compressed data repeated as many times as that
  holds (the header's repetition fields). Data pages are numbered from 3;
  a compressed section's page holds its data's size, not the page size,
  coded and interleaved; a plain section's page (encoding 1) is coded and
  not interleaved, the page sized as if its whole room were coded: its
  data padded with zeros to a multiple of 8, then the 4 parity bytes of
  each code word of 251 bytes, then the padding bytes of the file's
  random encoding from their first, up to the page's end; the last word's
  rest is those padding bytes, also where the page is too short to hold
  them all (the summary information of 88 bytes in a page of 0xa0).
  Found on the summary, application information and preview pages of
  every R2007 drawing in `dwg/samples/a` (mitcad#4877; a strict reader
  opens the files written so); `r2007::check` checks them. That reader
  refuses a file whose file header's CRCs or maps' CRCs are zero, and
  opens one whose check data is (mitcad#6601). The checksums and CRCs read
  their data in an order of their own (`r2007::crc_order`: each 8 bytes
  as bytes 6, 7, 4, 5, 2, 3, 0, 1, then 4 left as 2, 3, 0, 1, the rest as
  it is). Their seed of n bytes is n * 0x343fd + 0x269ec3 and that once
  more, the second in the high half over the first. A page's checksum is
  the page checksum of its data uncompressed seeded with the seed's low
  half; its CRC (the entry's last field), and the maps' (the file
  header's 0x10 and 0x80 for the page map compressed and not, 0xd0 and
  0xa8 for the section map), is the 64-bit CRC of 0xAD93D23594C935A9
  reflected, of the bytes as stored, its register starting at the seed's
  complement, not complemented at the end. The file header's CRC (0x108)
  is ECMA-182's (not reflected) of its data with that field zero, from a
  register the same in every file (0x686a5c74bb328be4); the CRC of its
  data compressed (0x10 before it) too, from a register that depends on
  the compressed size only. Checked on every page of
  the format's own R2007 drawings in `dwg/samples/a` and one more
  (`r2007::check`). The sections' name hash codes are taken as the files
  have them.
- **The R2007 file header's checks** (the specification's 5.2.1, 5.11
  and 5.12, checked on the format's own R2007 drawings, mitcad#4877):
  those registers are the specification's second seed of the size
  (`update_seed2`, the normal CRC complemented at the end), so the CRC
  of the data as stored is known for every size. The random seed (0x100)
  makes a table of 0x270 values whose first 0x80 are the padding bytes
  (the header page's room after its data's copies and after its code
  words starts with them); each random value taken is two entries, the
  high half first. In the specification's order the files take the
  section map's and the page map's CRC seeds (0xe0, 0x20), the check
  data's two random values and its encoded CRC seed, the encoded CRC
  seed (0xf8) and the checking sequence's key (0x08 before the data); an
  encoded seed is a random value with ten bits of the seed (0, at 0xf0)
  spread in it. The checking sequence's CRC (0x00 before the data) is
  the normal CRC of the key and the key rotated by its low five bits,
  from the first seed of 16; the check data (the page's last 0x28
  bytes) holds the normal and the mirrored CRC of eight values made of
  the two random values by rotation, the random values and the encoded
  seed. Where in the table a file's values start differs from file to
  file (the writer starts after the padding).
- **R2004 compression:** a copy's offset counts back from the last byte
  written, plus one (offset 0 is the byte just written).
- **R2007 compression:** literal runs are stored in the byte order of the
  specification's table (5.10.1), which the reader applies per run of up
  to 32 bytes; an opcode with high nibble 0 after a copy starts a literal
  run.
- The R2004 masked page header's mask is `0x4164536b` XOR the page's file
  address.

## Bit codes and objects

`bits`: B, BB, 3B, BS, BL, BLL, BD, DD, BT, BE, RC, RS, RL, RD, MC, MS,
H (handle references, offsets applied to the referring object's handle),
T/TU/TV, OT (a bit short before R2010, a bit pair and one or two bytes
after), and from R2007 the object's string stream (the flag bit before
the end of the data, the size before it, and the 0x8000 extension).

- **BLL:** the byte count is read as three bits (0 to 7); the
  specification's "3B" cannot give every count.
- **Objects:** MS size; from R2010 the handle stream's size (MC); OT;
  from R2000 to R2007 the data's size in bits; the handle; extended data;
  for entities the graphics flag (and data); R13-R14 the size in bits.
  The data then starts with the common entity or object data
  (20.4.1, 20.1); the handle stream starts where the data ends.
- **Entity colours (R2004 on):** the flags are the high byte of the bit
  short, an RGB value (0x8000) is read as a bit long, a transparency
  (0x2000) as a bit long, a colour book handle (0x4000) is in the handle
  stream.
- **Table entries' colours (R2004 on):** the index is 0 and the value
  beside it gives the colour, its method in the high byte: 0xC0 by layer,
  0xC1 by block, 0xC2 a true colour, 0xC3 an index. The 3D import and the
  2D read share one rule (`to_dxf::frame::color_of_value`; mitcad#6291).
- **A layer that is off:** up to R2000 its colour's index is negated; from
  R2004 on the 2 bit of its flags says so (`objects::Layer::off`;
  mitcad#6291).
- **The common entity handles:** owner (entity mode 0), reactors, the
  extension dictionary, R13-R14 layer and line type, R13-R2000 previous
  and next (when not implied), R2004 the colour book handle, the layer,
  line type, material (R2007), plot style, visual styles (R2010); the
  entity's own handles follow.
- **INSERT and MINSERT:** from R2004 the owned object count only when
  attributes follow.

## Header variables

`header` reads the variables of chapter 9 up to `$INSUNITS`, taking the
model space's `$EXTMIN` and `$EXTMAX` on the way. Texts and handles of
R2007 and later are in their own streams, which the reader skips; the
start of the data (an R2007 bit size, the R2013 `$REQUIREDVERSIONS`) is
found by the first value, which is 412148564080.0 followed by three 1.0
in every drawing.

## Classes

`classes`: the class number (from 500), the names and whether it makes
entities. The section's start differs between the versions and the
chapters (10.2 and 5.8) do not agree on every width; the reader tries the
layouts they describe and takes the one whose records number from 500.
Only the class entities the import uses need them: `MESH` and the
surfaces.

The writer gives each class of the format's own the application, flags
(DXF 90), drawing version and maintenance release that the class records
of the sample drawings have (mitcad#6406, `classes::KNOWN`; a multileader
style's version is that of the file from R2010 on, and the multileader's
is taken as its style's), and from R2004 on the number of the class's
objects in the file, those of a kind's fixed type (layouts,
placeholders) too. All of these were zero before, and a multileader's
application was not its own. A class of another program keeps the flags
and application its drawing gave it.

## The data storage (R2013 on)

`datastore`: the segment index, the data index and the data segments'
records with their objects' handles; a record larger than a segment is a
blob of pages. The B-rep record of a solid or region is the record whose
bytes are the binary ASM form. The section starts with the signature
`jard` and a file header of 0x80 bytes, as in every R2013 and R2018
drawing of the format's own program in `mitcad_testfiles`
(`datastore::SIGNATURE`; the specification names the field without its
value). The writer's `Acsd` was reported by a strict reader as a
signature mismatch (mitcad#4877). `datastore::write` writes the section
with the regions' bodies: its data segment, the blobs of the large ones,
and the indexes, schemas and search data that name each body by its
entity's handle.

## 3D content

| Entity | Comes in as |
|---|---|
| `3DSOLID`, `BODY`, `REGION`, surfaces with B-rep data (`PLANESURFACE`, `EXTRUDEDSURFACE`, `LOFTEDSURFACE`, `REVOLVEDSURFACE`, `SWEPTSURFACE`, `NURBSURFACE`) | Bodies: the B-rep record (text form in blocks, masked c → 0x9F - c, up to R2010; binary form in the entity or in the data storage) parsed by `mitcad_asm::asm` (`AsmFile`, the text through `asm::text`) |
| `3DFACE` | Mesh bodies: one per block, layer and colour |
| `POLYLINE` polyface mesh (with its vertices and face records) | A mesh body |
| `POLYLINE` polygon mesh (M × N vertices, closed in M or N) | A mesh body |
| `MESH` (subdivision mesh) | A mesh body of its control mesh |
| `INSERT`, `MINSERT` | Occurrences of the block's component (`scene::Plan`), or copies |
| 2D entities, 2D and 3D polylines, paper space | Left out, counted by type with why |

- **The text form:** its records as in the binary form; `asm::text`
  writes them as the binary form for `AsmFile`. Logical words become
  booleans (`reversed`, `double`, `in`, ... true; interval ends `I`
  infinite, `F` finite), positions and enumerations are read by the
  geometry cursor in their text spelling. Versions before 700 get the
  history integer and pointer after the attribute pointer; files without
  an `asmheader` record get one.
- **Subdivision meshes:** read as version, blend crease, level, the
  vertices, the face list (each face its vertex count and indices), the
  edges and the creases (the order DXF writes them in); a mesh that does
  not read so is left out with why.
- **Mesh faces:** a convex face is cut into triangles as a fan from its
  first corner, one with an inward corner by ear clipping in its plane
  (`mitcad_geom2d::triangulate`, mitcad#6466), so that the triangles
  neither leave the face nor lie over each other.
- **Polylines' vertices:** from R2004 the polyline's list; before, the
  chain from its first to its last vertex; else the vertices it owns, by
  handle.

## Plan of components

`scene::Scene` collects each block's bodies, meshes and inserts (model
space too), the layers and their colours, and accounts for every entity.
`Scene::plan` makes the components: a named block with 3D content is a
component placed by each insert whose transform (OCS of the extrusion,
insertion point, rotation, scale, base point) is rigid; anonymous blocks
and inserts that scale or mirror are copied into the inserting component
with the transform; an array insert places one occurrence per cell.
Colours: the entity's own, `BYLAYER` the layer's, `BYBLOCK` the
inserting entity's.

What the drawing does not show is planned as hidden (`PlacedItem::hidden`,
`Child::hidden`), and the import brings it in hidden (mitcad#6291,
mitcad#6300):

- A body that is invisible on its own, or on a layer that is off or frozen.
- An insert that is invisible or on a frozen layer hides everything it
  places. Its occurrence is hidden, the shared node is not; the content of
  an insert that is copied in place is hidden body by body.
- A block's content on layer `0` has the colour and the state of its
  insert's layer (an insert on layer `0` in a block that of the insert
  around it). In model space layer `0` is a layer like the others.
- An insert on a layer that is off hides only the content on layer `0`.
  When that is all the block shows, the occurrence is hidden. When the
  block also shows content on layers of its own, the insert places a second
  node of the block, in which the bodies on layer `0` are hidden: an
  occurrence cannot hide a part of a shared component.

A node has one colour per body, its first insert's; the inserts that hide
what they place are planned after the others of their block, so that a
shown one gives the colour.

The plan places at most `scene::PLAN_BUDGET` (10^6) bodies and
occurrences in the world, an occurrence's contents counted once per
occurrence at every level (an array may have 32767 × 32767 cells, and
nested arrays multiply); what does not fit is left out with a warning
(mitcad#931). The cells of an array are made one at a time.

## Damaged and hostile files

The reader runs on files from anywhere (in the import worker process):
a damaged field gives `DwgError::Corrupt`, never a panic or an
allocation the file's data does not back (mitcad#931). Offsets and sizes
read from the file are added with checks (`container::span`); a section,
page or system page that claims more than 64 times the file (at least
1 MiB, `container::size_limit`) is refused; decompression is not
pre-sized from the size a page claims, and an R2007 data page keeps only
the bytes its data gives (the section's bytes are zeros past them); an
R2004 page decompresses into at most 0x7400 bytes or what its section
still takes; lists counted by a field of the file grow with the data
read rather than being allocated for the count.

### Recover

`recover::recover` (mitcad#5229) reads what `to_dxf::convert` refuses,
as far as it can be read, and counts what was damaged (`Damage`, where
each fault is in its `details`): R13 to R2000, a section past the end of
the file is read up to it (one that starts past it is missing); R2004
on, a page whose data checksum fails, or whose data ends early or stops
decoding (`lz::decompress_partial`), is read as far as it decodes, a
page not found as a data page is skipped, and when the page or section
map cannot be read (a file cut short loses them: they come last) the
data pages are found by a scan of the file and the sections told apart
by their content (the header's and the classes' sentinels, the objects'
first word, the object map the section that decodes to the most
entries). The object map's runs are read up to their faults, the entries
after one skipped and counted; objects whose own CRC fails are left out,
unless none passes (a writer that fills the CRC otherwise); and when
anything was damaged the objects' bytes are walked object by object
(each one's size and CRC, past a fault the next object whose size and
CRC hold, and its next one's too), so that the objects the map lost are
found again. A panic inside is caught and
said as a file whose data could not be read past its damage. The
content is then converted as a whole file's (`to_dxf::convert_sections`).
Tests: `recover_tests.rs` (the test drawing of R2000, R2004 and R2018
cut at a byte, a page's or the object map's bytes changed; a file
beyond recovery).

R2007's own container (mitcad#5325, `recover_r2007.rs`) has no page
headers: where each page belongs is in the section map only, which comes
last. The file header is read from its first copy (0x80) or its copy in
the file's last 0x400 bytes, whichever's CRC holds (one with no CRC
written and its size field 0x70 next); the page map and the section map
from the first repetition of their data, or of their copy page's (the
page map's right after it, 0x28 bytes of the file header further on; the
section map's by its page number, 0xb8), whose CRC holds. With the
section map, each page of the four sections read is decoded as far as
it goes (`r2007::decompress_partial`: a literal run the data ends in
gives its whole 32-byte pieces) and its checksum and CRC are judged when
written (the test writer `r2007::write` writes zeros: not judged); a
page the end of the file cuts is read up to it (of interleaved code
words, the data bytes up to the first missing one), one not in the page
map or past the end skipped. Without it, the data pages of the page map
(the maps' own pages left out) are decoded one by one: a page's data
ends where its zero padding starts (the shortest length from there that
decodes whole), a page that does not decode is taken as stored as it is,
and the sections are told apart by their first page's content (the
header variables' and the classes' sentinels, the objects' first word
0x0dca or a whole object, the object map's first run with its CRC, or
cut short by the file's end). A section's later pages follow its first,
each a page size on: the first page's data rounded up to 0x400 (every
page size of the format's files and of MitCad's writers, 0x400 to
0xf800, is a multiple of it). Without the section map only a page the
file ends in counts as read in part. Tests: `recover_tests.rs` (the test
writer's R2007 drawing cut in the objects' last page; MitCad's writer's
cut in the object map's page and in the section map, two bytes of an
objects page changed, the file header's first copy garbled).

## Writer

`write::drawing` writes a 2D drawing (`mitcad_dxf::Drawing`: the drawing
export's sheet with a layer per pen, mitcad#728) as an R2000 (`AC1015`)
file, the version other drawing programs read most widely and the one
with the plain container: the sections one after another at the
addresses the file header's five locators give, nothing compressed.
MitCad's own code from the same specification as the reader; no
third-party writer.

The 3D content needs the `.f3d` reader's ASM code: the feature `solids`
(on by default; `core/ffi` asks for it) brings `scene`, `testfile`,
`solid::parse`, `mitcad-dwg-inspect` and the dependencies on `mitcad-asm`
and `mitcad-geom2d`.
`mitcad-model` uses the crate without it (`default-features = false`),
for the writer, the reader of the sections and objects and `flat`; so
the model does not depend on the `.f3d` reader, whose tests use the
model.

- **The file:** the file header (version, the preview's address, code
  page 30 (ANSI 1252), the locators of the header variables, the classes,
  the object map, the object free space record and the template record,
  their CRC XOR 0x3CC4 and the sentinel), the header variables, the
  classes, 0x200 bytes of padding, the objects in handle order, the object
  map, the object free space record (the object count, the update date,
  where the objects start), the template record (`MEASUREMENT`) and an
  empty preview. The second file header of R13 to R2000 is left out:
  nothing points to it, and readers find the sections by the locators.
- **The header variables:** every variable of chapter 9 for R2000, with
  the defaults of a metric drawing (ISO dimension values, `LUNITS` 2,
  `LUPREC` 4), `INSUNITS` and `MEASUREMENT` from the drawing's units, line
  weights shown (`LWDISPLAY` on, so the layers' weights show when the file
  is opened, mitcad#5403), the
  extents of what it holds, the paper as the limits, the creation and
  update dates, the handles of the tables, dictionaries, blocks and line
  types below, and identifiers made from the drawing's content and date.
- **The objects:** the ten table controls (blocks, layers, text styles,
  line types, views, UCSs, viewports, applications, dimension styles,
  viewport entity headers); layer `0` and the drawing's layers (a layer
  that is off has its colour negated and the 2 bit of its flags set, which
  the specification calls "on" but drawings leave clear on layers that
  are on; each layer's line weight, the nearest standard weight of
  `Layer::lineweight`, as its index in the flags' bits `0x03E0`, the
  default index 31 only for a layer without one, and a pointer to its line
  type, mitcad#5403); the text style `Standard` (font `txt`) and, for texts with Hangul, kana
  or other full-width characters, a style with a TrueType font of their
  script (`Korean`: `malgun.ttf`, `Japanese`: `msgothic.ttc`, `Chinese`:
  `simsun.ttc`; `mitcad_dxf::TextStyle`, mitcad#4020), the DXF export's
  choice; the line types
  `ByBlock`, `ByLayer`, `Continuous` and the drawing's own
  (`Drawing::linetypes`: the drawing export's `DASHED`, `CHAIN`,
  `PHANTOM`), each with its dashes as plain dashes, as the DXF writer
  writes them (mitcad#5403); the application `ACAD`; the
  dimension style `Standard`; the viewport `*Active` showing the whole
  drawing; the named objects dictionary with `ACAD_GROUP`, `ACAD_LAYOUT`
  (`Model`, `Layout1`), `ACAD_MLINESTYLE` (`Standard`),
  `ACAD_PLOTSETTINGS` and `ACAD_PLOTSTYLENAME` (a dictionary with the
  default `Normal`, a placeholder); `*Model_Space` and `*Paper_Space`
  with their BLOCK and ENDBLK entities and layouts. The classes are those
  three objects without a fixed type: `ACDBDICTIONARYWDFLT`,
  `ACDBPLACEHOLDER`, `LAYOUT`.
- **The entities,** in model space, colour, line type and line weight by
  layer, each linked to the one before and after it: `LINE`, `ARC`,
  `CIRCLE` (an arc of a full turn), `POINT`, `ELLIPSE`, `SPLINE` (by its
  control points and knots, or its fit points) and `TEXT` (left aligned
  on its baseline, a text of several lines as a text per line, each 5/3
  of the height below the one before).
- **Texts** are in code page 1252; other characters are written as
  `\U+XXXX`, and `%%` (which starts a control code) as `%%%%%%`
  (`write::encode`, `write::decode`).
- Where the specification lists a field only some readers expect (the
  count of further handles of the dimension style control, four shorts at
  the end of the header variables), it is written: a reader that does
  not expect it stops at the object's or section's size.

The reader decodes `LINE`, `ARC`, `CIRCLE`, `POINT`, `ELLIPSE` and `TEXT`
(`objects::EntityData`; one that does not read stays undecoded, as other
2D entities), a layer's line weight (R2000 on, from its flags) and line
type handle (`objects::Layer`), the line types with their dashes
(`objects::LineType`; one that does not read stays an object of its own)
and `$LWDISPLAY` (`HeaderVars::lwdisplay`, mitcad#5403), and
`flat::drawing` gives a drawing's model space back as a
`mitcad_dxf::Drawing` with its layers' weights and line types and its own
line types: the tests read what the writer writes. The import
leaves 2D entities out as before. `flat::sheet_drawing` (mitcad#3855,
Import Template…) gives the paper space's entities when it has any, else
the model space's, and counts the entities of that space it leaves out
(block references, polylines, hatches, images; not the viewports) in the
drawing's warnings as `skipped <count> <type> entities`, as the DXF reader
words them.

## 2D content as DXF's groups

`to_dxf::convert` (mitcad#4752) reads every object of a drawing of any
version into the groups DXF gives it, as a DXF file's sections
(`HEADER`, `CLASSES`, `TABLES`, `BLOCKS`, `ENTITIES`, `OBJECTS`), for the
drafting crate's DXF reader (`mitcad_drafting::dwg`). DXF is the same
database written as text: the specification lists each field's group
beside it, and each field goes to that group. Each group's `line` is its
object's handle.

- `frame.rs`: an object's frame in full (data, string and handle
  streams, extended data as 1000 groups, proxy graphics) and the common
  data of entities and objects with every handle.
- `tables.rs`: block records (with their blocks' own data), layers, text
  styles, line types (with their texts), named UCSs, applications,
  dimension styles; the viewport entity headers' records give only
  their names, and their control nothing (DXF has no such table, and the
  DWG writer makes the control of each file itself).
- `views.rs`: the view table's entries (named views of the model and the
  paper space: their view, clipping, mode, render mode, coordinate
  system, lighting and camera) and the viewport table's (the active
  viewport, each tile of a tiled configuration, every named
  configuration: their window, view, grid, snap, coordinate system icon,
  coordinate system, lighting) as DXF's `VIEW` and `VPORT` records
  (mitcad#4877). A drawing without any has neither table.
- `entities.rs`, `annotation.rs`, `hatch.rs`: the 2D entities. A 3D
  entity is left to the 3D import and counted; a 3D polyline and
  entities at an elevation are written flat and counted; an entity it
  does not decode is written as `ACAD_PROXY_ENTITY` with its proxy
  graphics (one without them is counted in `not_drawn`). `plane_entities`
  counts the 2D content: entities in the plane or parallel to it, not
  block references, viewports, vertices or lines rising off the plane
  (File › Open adds no drawing for a file with none).
- `annotation.rs` also reads arc length dimensions (`ARC_DIMENSION`, on
  the dimensions' common data); `mleader.rs` multileaders (`MULTILEADER`:
  the context data, its leaders and leader lines between DXF's
  `CONTEXT_DATA{`, `LEADER{` and `LEADER_LINE{` markers, the text or
  block) and their styles (`MLEADERSTYLE`), and a multileader's
  annotative context data (`ACDB_MLEADEROBJECTCONTEXTDATA_CLASS`: its
  version, default flag and scale, then the context data at that scale
  without its markers; one not decoded stays kept as stored, under its
  own type, mitcad#4877); `table.rs` tables
  (`ACAD_TABLE`: the block reference's part, rows, columns and their
  sizes, each cell's text or block; to R2004 as cells, in R2007 with
  typed values, from R2010 as a table content) and table styles
  (`TABLESTYLE`: the rows' text styles, heights, alignments, colors and
  borders; from R2010 read from cell styles). Each of these checks that the layout read ends
  where the object's data ends (`Obj::at_data_end`): one with fields left
  is kept as stored with the reason, rather than decoded wrong.
- `objects.rs`: dictionaries, dictionary variables, layouts with their
  plot settings, groups, multiline styles (their line types by the line
  type table's order before R2018), image definitions, multileader and
  table styles, image definition reactors (`AcDbRasterImageDefReactor`:
  its class version 90, its image 330), and from R2000 (mitcad#6406) a
  block's draw order (`SORTENTSTABLE`, `AcDbSortentsTable`: its block 330,
  then each entity 331 with its sort handle 5), the raster variables
  (`RASTERVARIABLES`: 90, frame 70, quality 71, unit 72) and named page
  setups (`PLOTSETTINGS`: a layout's `AcDbPlotSettings` part and the
  shade plot's visual style, 333), laid out as the sample drawings'; one
  that does not read to its data's end is kept as stored under its own
  type, and so is a plot style's placeholder (`ACDBPLACEHOLDER`, of the
  fixed type 0x50, no data and no groups of its own); `context.rs` the annotative
  context data (mitcad#4877) of texts, multiline texts without columns,
  aligned and radial dimensions, block references and hatches
  (`AcDbObjectContextData` 70 and 290, `AcDbAnnotScaleObjectContextData`
  340, then each kind's part: a text's alignment 70, rotation 50 and
  points 10 and 11; a multiline text's attachment 70, direction 10,
  place 11 and 12, sizes 40 to 43; a dimension's block 2, text place 10,
  flags 293 to 298, 70, 71, 280, rotation 140, point 11; a block
  reference's rotation 50, place 10, scales 41 to 43; a hatch's pattern
  lines 78, 53, 43 to 46, 79 and 49); `region.rs` regions with their
  modeler data in the text form (`AcDbModelerGeometry`, 70 1, the record's
  lines in groups 1, one over 255 characters broken between two fields
  into further lines, as a strict writer breaks its records, and in
  groups 3 only inside a string too long for a line (mitcad#6446); masked
  as DXF masks them: c → 0x9F - c, the
  space kept, a masked `A` as DXF's caret and a space) or in the binary
  form (290 and the body's revision 2, the body itself, from the entity
  or the data storage, a record of the `ACDSDATA` section with the
  region's handle, 320, and the bytes, 310); a region of the binary form
  whose wireframe leaves the drawing's plane is left to the 3D import;
  `field.rs` fields (`FIELD`, `AcDbField`: evaluator 1,
  code 2 and 3, children 90 and 360, objects 97 and 331, flags 91, 92,
  94, 95, error 96 and 300, data sets 93 with a key 6 each, the value
  after 7 `ACFD_FIELD_VALUE`, its text 301 and 9, its length 98; a
  value's flags 93, type 90, data 91, 140, 1, 92 and 310, 10 or 330,
  unit 94, format 300, text 302 and 304 `ACVALUE_END`) and field lists
  (`FIELDLIST`: `AcDbIdSet` with 90 and a 330 per field, then
  `AcDbFieldList`) from R2004 (R2004's format 4), and a table's field cell given its field's
  text (the text a field shows, put together from its children). Every
  other object is kept as stored; a proxy object of the drawing with its
  class (91) read from its own fields.
- Kept as stored: an application group `{MITCAD_DWG` with the type (70),
  the handle stream's size (90, from R2010) and the object's bytes from
  its type on (310), so that a writer can put it back.
- `mod.rs`: ownership and order (a block record's owned list from R2004,
  its first and last entity and the entities' links before), the
  viewports numbered (DWG keeps no number: the first of a layout by
  handle is its paper's own, DXF 69 1), the names of the handles, texts
  before R2007 in code page 1252 with the file's code page as
  `$DWGCODEPAGE`.

`fixture.rs` writes an object's streams and the container of every
version for tests without the feature `solids`; `sample2d.rs` is the 2D
test drawing of every version written with it (the drafting crate's and
the model API's tests read it too).

Table overrides (mitcad#4877, as the specification gives them, no
sample has one): before R2010 a cell's overrides in R2007's layout in
every version (alignment, fill, colors, text style, text height, each
border's color 69/65/66/68, line weight 279/275/276/278 and visibility
289/285/286/288; the text style's handle after the cell's own), the
whole table's overrides of its style after the cells (93 and its
values: 280, 70, 40, 41, the rows' colors 64,
fills 283 and 63, alignments 170, text styles 7, heights 140; their
handles after the cells') and of its borders' colors (94), line weights
(95, 274 to 279) and visibility (96, 284 to 289); from R2010 a cell's
content format's overrides of its alignment, color, text style and
height, as the cell's overrides. That the header row is left out (281) is
the flag 0x2 of 93 alone: no value follows it. In R2007 the edges a cell
overrides are in its 172, and in that of the cell across the edge too,
there as a virtual edge (178): `from_dxf` writes both, as the
specification says (mitcad#6601; not yet opened by a strict reader).

Not decoded yet (kept as stored, the reason in the warnings): the
context data of other kinds (a hatch's per view, a multiline text's with
columns, leaders', the other dimensions'); a cell's value of an object; a field with a
value of a type that is none of the specification's or a field list
with its bit set (kept as proxy objects); `XRECORD`s; of the header,
only the units, extents and handle seed.

## 2D drawings from DXF's groups

`from_dxf::write` (mitcad#4877) is `to_dxf`'s inverse: it writes a
drawing's DXF groups (what the drafting crate's DXF writer writes) as a
`.dwg` file, each object in the layout the reader reads, so that the
reader reads the same groups back. Its tests are that round trip: the
2D test drawing of every version written is converted, written and
converted again, every record of its tables, blocks, entities and
objects compared by handle.

- **Versions:** R2000 (`COMPLETE`, the version a drawing without one of
  its own is written in) is written whole, its header variables from the
  drawing's (`write::header_r2000`, `write::assemble_r2000`, as the
  drawing export writes them); R2004, R2010, R2013 and R2018 whole too
  (`write::header_vars`, `write::assemble_r2004`, below) and R2007 in its
  own container (below). R13 and R14 are refused.
- **R2007's own container** (`r2007::assemble`): the sections of R2010
  but the data storage, the header variables in full; the file header,
  the maps and the data pages coded as the format's own drawings code
  them, the maps' and the file header's copies, the sections' hash codes,
  the pages' checksums and CRCs, the maps' and the file header's CRCs;
  the file header's seeds, checking sequence, padding and check data made
  from the CRC random encoding of the drawing's seed (`r2007::Random`,
  mitcad#4877); the system pages' room after their code words zero. The
  writer checks the file as written (`r2007::check`, in debug builds),
  the check data and the checking sequence too.
- **The R2004 to R2018 file** (but R2007's): the file header with the
  version, maintenance release (0, 2 for R2010, 4 for R2018) and the
  pages of the preview, summary and application information; the masked
  header data with its CRC and its copy at the end of the file; the data
  pages from 0x100 with their masked headers and checksums; the section
  map and the page map (stored without its padding, then an empty system
  page header). Every page of a compressed section holds its whole page
  size (0x7400 bytes, the end zeros), plain pages are rounded to 0x80
  bytes. The sections, in the page order of the format's own drawings:
  the summary and application information (from R2007; R2004 leaves them
  out, as other writers' R2004 drawings do), an empty preview, no file
  dependencies, the data storage with the regions' bodies (R2013 on;
  empty without any), the revision history,
  the objects, the object free space record (32-bit fields to R2007,
  64-bit from R2010), the template record, the object map, the classes
  (eight zero bytes after their end sentinel), the auxiliary header (0x7b
  bytes, 0x87 in R2018) and the header variables. Section ids follow one
  another: the header variables 1 to the revision history 8, the others
  after them in page order, the file dependencies last but the data
  storage.
- **The header variables of R2004 on** are those of R2000 with each
  version's additions: the R2004 color form (`CECOLOR` and the
  dimension colors by their index), the R2007 string and handle streams
  (`MENUNAME` `.` there, as drawings have it), the R2013
  `$REQUIREDVERSIONS` and the dictionaries of materials, colors and
  visual styles from the named objects (none: null); the four shorts of
  R14 end them up to R2004.
- **Written:** the table controls and entries (block records, layers,
  text styles, line types, UCSs, applications, dimension styles, named
  views and every viewport table entry: the active viewport, the tiles of
  a tiled configuration and the named configurations, in every version),
  each block with its entities linked in
  order (R2000) or listed by its record (R2004 on), the model space and
  every layout's paper space with its viewports (each layout with the
  view it plots, by its name in R2000 and by its handle from R2004 on,
  and from R2004 on its viewports listed, the active one first), the
  entities the reader
  decodes (lines to images, polylines with their vertices, references
  with their attributes, dimensions of every kind, hatches with their
  gradients, viewports, multilines), the dictionaries, layouts, groups,
  multiline styles, image definitions, scales, dictionary variables and
  `XRECORD`s (MitCad's constraint records among them); multileader
  styles from R2007 on, and in R2007 multileaders and their
  annotative context data (`from_dxf::mleader`: each part of the context
  data found by its markers, a group missing taking the format's
  default); image definition reactors and the annotative context data of
  the other kinds the reader decodes (`from_dxf/context.rs`), a block's
  draw order (the entities the file has, each with its sort handle), the
  raster variables, named page setups and plot styles' placeholders in
  every version (mitcad#6406;
  before, they were kept as stored and a file of another version lost
  them), regions
  (`from_dxf/region.rs`: up to R2010 their modeler data's lines as the
  text form in the entity, from R2013 on their binary body in the data
  storage, the entity naming its revision); colours, line
  weights, plot styles, reactors, extension dictionaries and other
  applications' extended data (by their `APPID`). A table control's
  reactors and extension dictionary are those its `TABLE` head names
  (mitcad#5323), and the reader names them in the head again: the LAYER
  table's extension dictionary holds the saved layer states
  (`ACAD_LAYERSTATES`, one `XRECORD` per state), which so come through a
  `.dwg` in every version written.
- **Tables, table styles, fields and the field list** (mitcad#4877,
  `from_dxf/table.rs`, `from_dxf/field.rs`; tables laid out in every
  version but in a file only in R2007, below): a table in each version's
  layout (in R2004 a text cell's text, or its field's handle and no text:
  every text cell has that handle after the table's block and style, NULL
  for none, which the writer left out before mitcad#6406 as the reader did
  not expect it; in R2007 a text cell's text as a
  typed value, a string, and a field cell's text shown with no data and
  its field's handle, from R2010 a table content: columns, rows, each
  cell's value, field or block with its attribute values, the merged
  ranges from the cells' spans), a cell's overrides of its alignment,
  fill, colors, text style, text height and borders, the whole table's
  overrides of its style and borders (before R2010; from R2010 a cell's
  alignment, color, text style and height in its content's format, and
  the warnings say what R2010's layout has no place for: a cell's fill
  and borders, the whole table's overrides); a table style's rows (to R2007) or its
  cell styles (from R2010, the table's own with the margins); fields and
  the field list from R2004 (R2004's format string and typed values of
  their type and data only), each field's evaluated text written as it
  was: MitCad does not evaluate fields; values of every type of the
  specification's, a result buffer as a buffer.
- **A multiline text's columns in R2018** (mitcad#5254) are fields of the
  `MTEXT` itself after its background: a bit, and when it is set the
  class version (0), the default flag (DXF 70), the application's handle
  (`ACAD`'s, in the handle stream before the style's), the attachment,
  the direction, the insertion point, the box's width and height and its
  extents', then the column type and, when there are columns, their
  count, width, gutter, auto height, flow reversed and each column's
  height (dynamic columns of manual height). The writer writes them from
  the DXF's embedded object (`101 Embedded Object`) and sets the bit only
  for a text with columns; the reader gives them back as that embedded
  object. A text without columns has the bit clear and nothing after it.
- **Regions** (up to R2010, whose files keep the body as text): each line
  of the body ends in CR LF, and in the masking a space stays a space
  (0x20), as in the specification's example (`solid::stored_text`,
  mitcad#6601; a strict reader refused bare line feeds and masked
  spaces). From R2013 on the body is in the data storage, byte for byte.
- **Kept objects** (`{MITCAD_DWG`: proxies, the format's associative
  objects and the rest the reader keeps as stored) go back as they were,
  under their class's number in the file written, when it is written in
  the version they came in (the group's own, 1, else
  `Options::kept_version`). Into another version an object or an entity
  goes as a proxy of its class (`ACAD_PROXY_OBJECT`, type 499, and
  `ACAD_PROXY_ENTITY`, 498; `from_dxf/proxy.rs`): its common data, its
  class, the version its data is of, and that data as it was: its bits, a
  string naming its class (`cn:` and the C++ name), its strings and its
  handles. A strict reader opened the files of every pair of versions
  tried but R2004's data in R2000 (mitcad#6601). Left out, as `<type>
  (stored in <version>)`, are therefore those into R2000, and data of
  R2007 or later in R2004, where no place is known for the stream of its
  strings; data from before R2007 has its texts among its bits and stays
  so in a later file (mitcad#6406). An object with data in the file's data
  storage (R2013 on) goes into no other version.
- **Every kind the version has a place for is written** (mitcad#6601):
  tables from R2004 on, multileaders and their context data from R2007 on.
  Until a strict reader's run of 24.12.2026 opened them, the versions
  without another program's drawing to check against were left out.
- **The 3D entities of a mixed drawing** (`bodies.rs`,
  `to_dxf/carried.rs`, `from_dxf/bodies.rs`, mitcad#6601):
  `to_dxf::convert_with_bodies` gives, beside the groups, each solid,
  body, region out of the plane, surface, mesh and 3D face as the file
  stores it, its body in the data storage too, and a light record of it
  in `OBJECTS` (`MITCAD_DWG_ENTITY`: its handle, reactors, extension
  dictionary, block and type). `from_dxf::write_with_bodies` puts them
  back into a file of the same version unchanged, at their places among
  the block's entities (a mesh with its vertices). One that cannot go back
  so (another version, a body missing in the data storage, an object it
  needs or its block gone, bytes that do not read) is left out with what
  it owns and counted in `Written::bodies_left_out`, apart from
  `left_out`: the save asks. `convert` and `write` know nothing of them.
- **Left out and named** in `Written::left_out`: fields, the field list,
  tables and table styles in R2000 (which has none: written there, a
  strict reader refuses the file as damaged), a table without a row or a
  column, a region without its body in the version's form, the context
  data of other kinds, the objects the writer has no
  layout for; in R2000 and R2004, which have no multileaders, a
  multileader's groups, its style and its context data (the drafting
  crate's writer never gives a multileader there: its `.dxf` and its
  `.dwg` of those versions have each as the older equivalent, leaders
  with its multiline text or block reference, linked to each other).
- **What belongs to what is left out** (mitcad#6524,
  `from_dxf/belongings.rs`, after everything is written): an object whose
  owner is not in the file is left out with all it owns and counted (a
  left-out multileader's extension dictionary with the dictionaries under
  it, a left-out table's fields and their children), unless something
  else in the file names it: a dictionary's entry, an extension
  dictionary, a part's handle or a hard pointer, an extended record's
  (DXF 340 to 369, 390 to 399, 480 and 481) too. Then it stays with what
  it owns, and what names it is its owner. Reactors and a field list's
  soft pointers keep nothing, as in the format. Dictionaries, groups and
  field lists are then written without the objects the file does not have,
  and every object's reactors and extension dictionary are those it has:
  the common data of the bytes written is rewritten and the rest of its
  bits copied, so an object kept as stored is mended the same way.
- **What an entity or a field names in its own data** (mitcad#6533, the
  same pass): a hatch, a leader, a viewport, an image or a field that
  names an object the file does not have is written again without it. A
  hatch's boundary objects (DXF 330) and a viewport's frozen layers (331)
  are counted without the missing ones; a leader's annotation (340), a
  viewport's clip outline (340) and its other references, an image's
  definition and its reactor (340, 360), a field's children and objects
  (360, 331) and an object as a field's value (330) are none (0). A
  field's lists keep their length, as its code names what is in them by
  its place. What is drawn stays: the hatch's boundary curves, the
  leader's points. An entity or object kept as stored is not looked into
  for these.
- **Tables, multileaders, context data, multilines, materials and plot
  styles** (mitcad#6535, the same pass): none (0) where the file does not
  have what they name. A table's style and block (342, 343), its cells'
  fields, blocks and attribute definitions (344, 340, 331; a cell without
  its field shows its own text); a multileader's and its style's styles,
  line types, arrow heads, blocks and attribute definitions, in its context
  data and leader lines too; the scale of annotative context data (340); a
  layer's and every entity's material and plot style (347, 390), those of
  attributes, vertices, their ends and a block's own entities too: by layer
  then. A multiline (340) has the style of its name (2) then, or the
  standard one, if the file has it. An image definition reactor's image
  (330) is its owner in a `.dwg`: the reactor goes with it.
- **Tables' entries, layouts and the header** (mitcad#6548): the same pass
  writes an entry of a table or a layout again without what the file does
  not have. A dimension style's arrow blocks and line types (341 to 347),
  a named coordinate system's base (346), a block record's layout (340),
  the text and shape styles of a line type's dashes (340), a view's and a
  viewport table entry's background, live section, coordinate systems,
  visual style and sun (332, 334, 345, 346, 348, 361) and a layout's active
  viewport and coordinate systems (331, 345, 346) are none (0) then; a
  dimension style's text style (340) is the standard one, and the model's
  layout names the active viewport table entry, as when the drawing gives
  none. The header, written last, names a dictionary and the current
  multiline style only when the file has them; the multiline style is the
  standard one, or the first the file has.
- **Extended data, extended records and page setups** (mitcad#6551, the
  same pass): a handle in extended data (DXF 1005) of any entity, object
  or table entry is none (0) where the file does not have what it names.
  It is taken out of the bytes written, so an object kept as stored is
  mended too; there a missing layer (1003) is none as well, and a run of an
  application the file does not have goes. In an extended record the
  handles the format keeps right (330 to 369, 390 to 399, 480 and 481) are
  none in their place, as an application reads its data in order; 320 to
  329 stay as the drawing has them, as the format takes these as they are
  and only their application knows what they mean. A page setup's visual
  style (333) is none.
- **A block's entities** (mitcad#6551): whether an entity is written is
  known before anything is (`from_dxf/entities.rs`, `supported`), also of a
  dimension of an unknown kind and of one kept as stored whose bytes do not
  read. The block record's list, the layout's viewports and in R2000 the
  links between the entities have only those written. An entity of the
  `ENTITIES` section whose owner is a block other than the two spaces is
  written in that block.

## Tests

- `write` in `core.dwg`: a drawing of every entity kind written and read
  back: every object read, the header variables, the classes, the layers
  (one off), the entities' links, the geometry exactly and the texts with
  their characters; the file header's CRC, each object's CRC, the free
  space record, the template record and the preview; an empty drawing;
  invalid geometry refused; the layers' line weights and line types and
  the drawing's own line types with their dashes, line weights shown
  (`layers_keep_their_line_weights_and_line_types`, mitcad#5403).
- `core.dwg`: the bit codes (the specification's examples), the CRCs, both
  compressions, the object map and the data storage round trips, and a
  test drawing (`testfile`: a small truss of blocks, solids in both forms,
  3D faces, a polyface and a subdivision mesh, a line) written and read
  back in every version: header variables, classes, objects, the B-rep
  records parsed and converted, the scene and the plan. A layer of an
  indexed colour, of a true colour and one that is off, from its fields
  and in a whole drawing (`testfile::test_case("layers")`), as R2000,
  R2004, R2010 and R2018 store them (mitcad#6291). In the same versions
  what a drawing hides (`test_case("hidden")`): frozen layers, invisible
  entities, layer `0` in blocks (mitcad#6300). In every version meshes
  whose faces have an inward corner (`test_case("inward-corners")`), by
  their areas (mitcad#6466).
- `asm::text` in `core.f3d`: MitCad's ASM test bodies written in the text
  form convert exactly as their binary form.
- `to_dxf` in `core.dwg`: the 2D test drawing (`sample2d`) of every
  version as DXF's groups: the header, the tables, every entity with its
  groups, a reference with its attribute, the block, the layout, the
  numbered viewports, the group, what is kept as stored, shown by proxy
  graphics, flattened and left to the 3D import; the dimension style
  table; the arc length dimension, the multileader and its style, the
  table and its style in each version's layout (a typed value's text and
  a cell's overrides as R2007 stores them); fields from R2007 (a text's
  field of a variable under its extension dictionary, a table cell's
  field of an expression, the field list) with their groups and the
  cell's text; the 2D content counted, none in the 3D test drawing and
  in the writer's empty drawing. The drafting crate's
  `the_sample_drawings_field_cells_show_their_text` reads both
  `blocks_and_tables` samples (`MITCAD_DWG_SAMPLES`): their tables' field
  cells' texts, the fields and the list kept, and the same after writing
  each DXF version with tables and reading it again.
- `r2007` in `core.dwg`: the codes' words vanishing at their roots, page
  checksums and CRCs of drawings of the format's own program, the file
  header's data compressed to a size of a known register, and with
  `MITCAD_DWG_SAMPLES` the R2007 sample drawings' file headers, maps and
  data pages coded as `r2007::Code` codes them, every page's checksum and
  every CRC (`r2007::check`).
- `from_dxf` in `core.dwg`: the 2D test drawing of every version
  written read back the same, record by record (the R2000 file's header
  too), what each version has no place for left out, counted and said; a
  layout's viewports, the
  active one first, and the view it plots; the R2004 to R2018 files
  whole (the header data's CRC and copy, the page map, each page's checksums, compressed pages of their whole
  size, the sections with ids one after another, the auxiliary header,
  the header variables read back); the R2007 file whole (its code words,
  the maps' and the file header's copies, every page in the page map,
  each page's checksum, every CRC, the sections with their hash codes,
  the drawing read back; with `MITCAD_DXF_PROBE_DIR` kept as
  `4877/sample2d-R2007-own.dwg`); the
  table, table style, fields and field list of every version read back
  with the same groups, R2007's fields written in R2004 and read in its
  layout, merged and block cells in each table layout, a cell's and the
  whole table's overrides in every version and a field's values of the
  types 16, 32, 128, 256 and 512 from R2004 (`from_dxf/table_tests.rs`,
  with `MITCAD_DXF_PROBE_DIR` kept as `4877/layout-table-overrides-<version>`
  and `4877/layout-field-<type>-<version>`); a kept constraint group written
  back as stored, into another version as a proxy object with its data,
  strings and handles where the version takes it (every two versions
  tested, kept as `4877/proxies-<from>-<version>.dwg`); a
  region (its body as text to R2010, from R2013 on byte for byte in the
  data storage), an image definition reactor and the context data of each
  kind decoded, in every version, and a dimension's context data from the
  drafting crate's fewer groups (`kinds_tests.rs`, kept as
  `4877/kinds-k-<version>.dwg`); MitCad's constraint records in every
  version; a stored object retyped to its class's number; R14 refused.
  Its `mleader_tests`: a multileader with its style and its context data at
  1:2 written from R2007 on and read back (its text, style, the style's
  colors by block, true and by index, the context data object's scale,
  flags and layout), the same groups when written again, kept as
  `4877/layout-mleader-<version>.dwg`; in R2000 and R2004
  the multileader, its context data and its style left out and counted,
  kept as
  `4877/layout-mleader-groups-<version>.dwg`; with
  `MITCAD_DWG_SAMPLES` the annotation scaling sample's multileaders,
  styles and context data all decoded and back in number in each
  version (the ctest `core.dwg-samples`), kept as
  `4877/layout-annotation-multileaders-<version>.dwg`, beside it the
  drawing without them (`layout-annotation-none-…`) and with nothing else
  (`layout-annotation-only-multileaders-…`), as a strict reader refused the
  first in R2013 and R2018 (mitcad#6601). A multileader
  without context data objects, `4877/layout-mleader-alone-<version>.dwg`,
  tells which record a strict reader's refusal is about; the same for tables:
  `layout-table-plain-…` (plain texts), `-field-…`, `-cells-…`
  (a merged and a block cell) and `-overrides-…` (mitcad#6406), and the
  overrides in parts, `-overrides-alignment-…`, `-fill-…`, `-text-…`,
  `-borders-…` (also by its colors, line weights, visibility and top edges
  alone) and `-whole-…` (the whole table's, before R2010; mitcad#6522).
- The probe files are those a drawing gives, but the ones for information
  (R2004's kept objects as proxies in R2000, made-up bytes). A strict reader
  settled where the specification's text and the drawings read differ
  (24.12.2026, mitcad#6601): it refused a table whose alignment override
  is a raw short and one from R2010 on without the block reference's
  record, so the writer's layouts stand.
- `from_dxf::bodies_tests` in `core.dwg` (mitcad#6601): the mixed test
  drawing (`sample2d::drawing_with_bodies`, without a table) written in
  every version with each 3D entity byte for byte as it was, its body in
  the data storage and its place among the 2D entities too; none in a file of another
  version; each reason one is left out for; with `MITCAD_DWG_SAMPLES` the
  samples' 3D entities the same, kept as `4877/sample-bodies-<version>.dwg`.
- `from_dxf::order_tests` in `core.dwg` (mitcad#6406): a draw order, the
  raster variables and a page setup written in every version and from a
  file of each version into every other with the same groups, an erased
  entity without a place in the draw order, one that does not read kept as
  stored; kept as `4877/draw-order-<version>.dwg`. The drafting crate's
  `dxf::draw_order_tests` take a draw order through `.dxf` and `.dwg`.
- `from_dxf::hatch_tests` in `core.dwg` (mitcad#6536): hatches whose paths
  end in a spline edge without fit data, have one with fit data before
  another edge or at their end, or give the count of no fit points,
  written in every version with the same edges and boundary objects, the
  fit data from R2010 on (the versions before have no place for it).
- `from_dxf::belongings_tests` in `core.dwg` (mitcad#6524): the 2D test
  drawing, the one of R2007 with its fields and the multileaders' drawing
  written in every version, every owner, reactor, extension dictionary and
  dictionary, group and field list entry an object of the file; what goes
  with a left-out table and multileader and is counted, what another
  object's name keeps and under which owner, an object kept as stored with
  missing reactors. What hatches, leaders, viewports, images and fields
  name (mitcad#6533), and tables, multileaders and their styles, context
  data, multilines, layers and entities' materials and plot styles
  (mitcad#6535), dimension styles, coordinate systems, block records, line
  types, views, viewport table entries, layouts and the header
  (mitcad#6548), extended data, an extended record and a page setup
  (mitcad#6551), when the version leaves it out: byte for byte the file of
  the drawing that names nothing there. The extended data of an object kept
  as stored; and the lists and links of blocks with entities left out for
  their own data, byte for byte the file without these (mitcad#6551).
- Every probe file under `4877/` has a manifest beside it,
  `manifest-<name>-<version>.tsv` (the file, its version, `must open` for
  what a drawing's file has in that version, a `layout-` file too, or
  `for information`; `from_dxf/probe_file_tests.rs` and the drafting crate's
  `dwg/probe_file_tests.rs`): the probe opens the files the manifests name.
- The class records (`classes`): each version's flags, versions, object
  counts and applications.
- `to_dxf::view_tests` and `from_dxf::view_tests` in `core.dwg`
  (mitcad#4877): the views' test drawing (`sample_views.rs`: three named
  views, the model space tiled in two and a named configuration) of
  every version read as its `VIEW` and `VPORT` records, group by group;
  written in its own version and read back the same, written from R2018
  into every version with what that version stores, and with groups left
  out given the new drawing's defaults. The drafting crate's
  `dwg::view_tests` keep them through `.dwg` and `.dxf` (with
  `MITCAD_DXF_PROBE_DIR`: `4877/views-<version>.dwg` and
  `4877/views-dxf-<version>.dwg`, each with its `.dxf`).
- `cli.import_dwg_<version>`: the test drawing imported through OCCT.
- `tools/ui-dwg-import-test.sh`: the test drawing opened in the
  application: Cancel while the import process reads it and while the
  window reads the imported design, the window answering throughout
  (mitcad#589).
- `dwg.corpus`: the trial models under `MITCAD_DWG_CORPUS`
  ([development.md](../../docs/development.md#dwg-corpus)).

`mitcad-dwg-inspect <file.dwg>` prints what the reader finds (sections,
header, classes, object counts, objects not read, the account and the
plan, each B-rep record's parse).
