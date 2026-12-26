# .ipt import

Part of the [import documents](../README.md#documents).

mitcad#60. The code is not in this crate: [core/ipt](../../ipt/README.md)
reads the file (compound file, property sets, segment database, the B-rep
record, the definitions segment) and decodes the part's design into this
crate's dump IR (`mitcad_ipt::design`); `core/ffi-imports/src/ipt_import.rs` runs
the import and `core/ffi-imports/src/ipt_history.rs` gives the bodies of the ASM
history the B-rep record carries (`StoredGeometry`), state by state, as
the `.f3d` import's `F3dGeometry` does for the `.smbh` blobs. Entry
points: `mitcad-cli import-ipt part.ipt [--save part.mitcad] [--report
report.json] [--reference part.stp [--max-relative X] [--deviation]]
[--bodies-only] [--no-verify] [--no-fallback] [--no-compare] [--time-limit
S] [--hang-limit S] [--dump design.json] [--design design.json] [--json]`, the `import_ipt`
command ([reference/import-export.md](../../model-api/src/reference/import-export.md#ipt-import)) and File ›
Open or Import in the application (the import process, as for `.f3d` and
FreeCAD documents; Cancel only).

- **With the history** (stages 2 and 3, the default): `import_design`
  replays the dump as it replays an `.f3d` design: the part's parameters
  with their expressions (`params.rs`), sketches, work planes and
  features, each checked against the state of the ASM history its
  operation made (the definitions segment's state table names it), with
  the fallbacks, the guesses the history settles (profiles, fillet and
  chamfer edges, hole positions, mirror planes) and the final comparison
  of this crate. The items are those of the browser, in its order.
  With `Options::validate` a definition that gives an item's state but
  leaves a body OCCT's checker finds invalid is not taken: the item takes
  the file's bodies (a cut checked only near its change made a part's
  body invalid). Since mitcad#6465 this holds for every way a definition
  is taken for a state: also for an item without a state of its own, one
  taken with an extrusion's other profiles and one whose state holds
  pending items' bodies too. Only the bodies the item made or changed are
  asked, not those that were invalid before it. (An item whose state
  cannot be rebuilt is still taken unchecked, and its note says so.)
  An item whose state the history does not hold, between states it does
  (a feature suppressed in the file, `StoredGeometry::item_without_result`),
  is skipped as one the file keeps no result for, as an `.f3d` item with
  result number -1 is: before, its definitions were tried against the
  states up to the next item's, and it was skipped or taken into a later
  fallback, often with a reason that did not apply (*its result is not in
  the file's history*, *the extrusion does not cut into any participant
  body*, *its edges were not decoded …*).
  A stored body of several lumps (disjoint solids in one body, as a join
  of a piece that touches nothing makes it in the file) comes in as one
  body per lump in the history states and the stored design, as the
  replay makes them (MitCad keeps disjoint solids apart); before, such a
  join's replay had one body more than its state and fell back. With `hang_limit` (`--hang-limit`; the application 90 s,
  `ipt.corpus` 300 s) the replay runs on its own thread, watched as the
  `.f3d` import's (*Hangs* above): an item whose kernel call does not
  return (a fuse of two revolved regions that never ended) takes the
  file's bodies in the next try.
- **Bodies only** (`--bodies-only`, and files without a definitions
  segment): one base feature per body, solids and sheet bodies alike; a
  body that OCCT cannot build is reported (`skipped`) and left out.
- The document's length unit becomes the part's (the model settings'
  unit code); the material is set when MitCad's library has it.
- Appearances (mitcad#1367, `core/ipt/README.md`, *Appearances*): with
  the history, each stored body takes the part's default appearance, or
  the one style all its faces have, and its faces of other styles theirs,
  as the `.f3d` import's appearances (`mitcad-import-appearances`; the
  report's `appearances`). An appearance of the file's `Protein` package
  comes in with its parameters; a library preset the file does not hold
  as a generic appearance of the style's own diffuse colour and opacity.
  The physical material is recorded where the package holds it. The
  import of the bodies only sets the same on its bodies (mitcad#1375, the
  report's `appearances` and a line of the text report), and a stored
  body of several solids gets its appearance on each of them.
- The report lists the part number, material, units, the release that
  saved the file, each B-rep record (ASM version, bodies, the states of
  the ASM history it carries) and each body (solid or sheet, valid,
  volume, area, faces); with the history also the parameters (records,
  model, user, those not the part's), the expressions (translated,
  agreeing with the stored values), the features and the replay's report.
- Assemblies (`.iam`, stage 4) are an import of their own, which imports
  each part this way ([*.iam import*](iam.md#iam-import) below).
- Not yet: body names, files whose B-rep record is not an ASM
  file (older releases); what the
  definitions segment does not tell (core/ipt/README.md, *What the files
  do not tell*) comes in as the bodies of the history states.
- A hole whose decoded position does not give its state also tries the
  history's guess (each piece of material the state removes); that guess
  cuts the replay's body with the state's, and when the two are nearly
  coincident (a body a fallback took to the previous state) OCCT's boolean
  can take minutes (two minutes for one hole of the test files): the item
  then has no time left for its definitions and falls back.
- A hole starts from the planar face through all its points that faces
  the way of its decoded direction (the outward normal of its face): a
  hole on a side wall at the height of a top face no longer takes the top
  face. A hole up to a face ends at the face its record names, found in
  the history state before it (plane or cylinder), as MitCad's hole up to
  an object (mitcad#2830); a face a shell made is found by the shell's
  face name (mitcad#2831). A flat hole up to a planar face ends on that
  face, as the file's does: MitCad's hole up to an object with `follow`
  (mitcad#2834), so that against a face that is not square to the hole (a
  drafted wall) no wedge is left under it. A hole with a drill point up to
  a planar face that is not square to its decoded direction ends on the
  face first too, then where its axis meets it, the history telling
  (mitcad#3108: a hole up to another hole's flat bottom tilted 2 degrees
  left a wedge the file's state has not); one up to a face square to it,
  and one up to a cylinder, still ends where its axis meets it.
- Sketch offsets come in as MitCad's offsets with their source curves
  along the chain, the curves they made as sketch curves (not reference
  geometry), so an offset of an offset follows its dimension; an
  ellipse's major and minor radius dimensions drive it, and a horizontal,
  vertical or parallel constraint of an ellipse holds its major axis
  (mitcad#2831).
- A face draft whose fixed edges lie at several heights along the pull
  direction, or lean out of the plane square to it, comes in as MitCad's
  draft with `fixed_edges` (mitcad#2834): each face turns about its own
  straight fixed edge until it makes the draft angle with the pull
  direction, as the file's does (a face with a straight fixed edge and the
  closed edge of a hole through it turns about the straight one). A part
  that fell back on two drafts now comes in fully parametric
  (mitcad#2890): one draft turns an extrusion's eight side faces about
  fixed edges at two heights, and the draft after it, about the first
  extrusion's start face, is flipped as decoded. That second draft had
  failed only because it ran on the body the first one's fallback stored:
  flipped, the kernel's draft gave an invalid shape there, and unflipped
  it added material where the file removes it.
- A rounding of a boss standing on a drafted wall, its edges along the
  wall, up its sides and round its end at one radius (16 edges,
  mitcad#2834), was built by the geometry kernel in a tenth of a second as
  a body that was not closed ("the fillet would leave the body open"),
  and the item fell back to the file's state after it, the rounding on its
  faces with it. The kernel ended the end edge's rounding against the wall
  in a point on the side's edge against the wall, which the fillet rounds
  too; OCCT port patch 2878 leaves that end to the corner of the two
  roundings (mitcad#2878), and both items come in parametric.
- A work plane offset from another plane runs along its own normal; where
  that normal lies opposite its base's in MitCad (a plane 40 mm under the
  XY plane with an offset of +40, its normal down, and the planes offset
  from it), the offset comes in negated, the parameter still driving it,
  read from the file (mitcad#2878).
- A mirror of features that copies face drafts (a boss with its drafts,
  roundings and the cuts into it) fell back: MitCad's patterns and
  mirrors of features repeated fillets, chamfers and threads on the copies
  but not drafts (mitcad#2878); they repeat drafts too since mitcad#3069.
  Its images of the roundings came within the tolerance of the file's
  state but not onto it (mitcad#3108): the bosses' roundings where they
  meet one side wall were repeated where the images meet the opposite
  wall, found at their mirrored places, which the file's images do not
  round. An `.ipt` mirror of features that holds a fillet or a chamfer is
  now tried first with its images rounding only the edges they have by
  their names (MitCad's mirror with `edges_by_name`), and gives the
  file's state exactly; every item after it no longer carries the
  difference.
- An extrusion whose prism holds less than its state adds or removes is
  not tried (`feasible`); that change is now the file's own, from the
  state before the item (mitcad#3108), not from the replay's bodies, which
  may carry an earlier item's difference within the tolerance: 47 mm³ of
  a body of 47 000 cm³ (1e-6) was 5 % of a later 938 mm³ cut, which was
  then not tried at all. Since mitcad#2966 an extrusion whose prism can
  make either the file's change or the change from the replay's bodies is
  tried (`feasible_any`): the file's state before an item may also hold
  material the replay's earlier items took away (an `.f3d` package's blade
  assembly: a cut of 44.2 mm³ asked for 49.3 mm³, not tried, its body then
  the file's and a later Delete Face failing on it).

## Corpus test

Real part files are kept outside the repository (`MITCAD_IPT_CORPUS`, a
path list of folders). The ctest `ipt.corpus`
([tools/cli/ipt-corpus.cmake](../../../tools/cli/ipt-corpus.cmake)) imports
every `.ipt` with `mitcad-cli import-ipt` (with the history), each in a
child process of its own, several at once (`mitcad_run_parallel`;
`MITCAD_CORPUS_JOBS`, `MITCAD_CORPUS_MEMORY`, `MITCAD_CORPUS_TIMEOUT`,
`MITCAD_CORPUS_JOBS=1` checks them in the script's process). Every body
must be built and valid, every expression of the part's parameters must
agree with its stored value (in the file and in MitCad), and the final
bodies must be the file's; the line per file gives the features' outcomes,
and no feature may fall back (come in as the file's stored bodies). A file
that does is listed in the corpus folder's `lab-queue.txt` and skipped,
with one line on the queue; it leaves the queue when the import lab gets
it fully parametric, with its narrow test (mitcad#2739,
[development.md](../../../docs/development.md#the-lab-queue-files-that-fall-back)).
A file with a STEP file of the same part next to it (`<name>.stp` or
`.step`) is compared with it: as many solids, each one's volume and area
within 1e-6 relative, unless the folder's `references.tsv` gives the file
a limit of its own (`<name>.ipt`, a tab, the limit, a tab, why). Such a
limit is for a reference that was not exported from the file and models
the part a little differently: it is the difference measured, rounded up
by a few per cent, so that a change in what the import reads still fails.
`core/ipt/tests/read/corpus.rs` checks the same files without OCCT: the B-rep
records split out of their segments and every body converts cleanly, the
parameters and their expressions, the features' history states.

The test corpus: 16 public NIST MBE PMI test parts
(11 saved by a 2021 release, ASM 226 and one 227; 5 by a 2024 release, ASM
229), each with STEP files of the same test case that the institute
published separately, made from other CAD systems' models of the case
(sources, terms and checksums: the test-file repository's `ipt/README.md`).
Results (dev build, 2026-10-08):

- Every file reads; every B-rep record splits out of its segment; all 22
  bodies (16 solids, 6 one-face sheets) convert without issues and are
  valid for OCCT's checker.
- The STEP references: one part matches within 1e-6 (3.3e-7). The others
  differ by 5e-4 to 4e-2 in volume or area, because the references model
  the parts differently (different face counts: 270 against 255 faces,
  6 against 8; one plate 3.0 mm thick in the reference, 3.02 mm in the
  part); no published STEP file was exported from these part files (each
  part was compared with all of its case's STEP files, AP203 and AP242:
  none matched better). Their limits are in `references.tsv`.
- Three parts saved by both releases (two saves made independently, ASM
  226 and 229) give the same solids: volume and area within 5e-7 through
  a STEP round trip, 3e-9 between the build reports; two parts were
  changed between the saves.
- With the history (2026-10-09): 2,785 parameters with their expressions,
  all agreeing; 344 features with their history states; of 607 timeline
  items 450 parametric, 53 partial, 92 fallback and 12 skipped (per kind:
  [core/ipt/README.md](../../ipt/README.md#results-on-the-test-files)); the
  final bodies are the stored ones in every part.
- Import times: bodies only 0.12 to 0.83 s per file and 45 to 63 MB (dev
  build, which optimises dependencies); with the history 0.2 s to 3 min
  (most under 20 s; the slowest has the hole above). The corpus test
  takes about 3 minutes with 6 files at once.

