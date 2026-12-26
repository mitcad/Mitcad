# The .f3d import: components, joints and assemblies

Components and occurrences, components of other documents, derived designs,
sketches on other components' faces, joints, assembly relationships and the
items without a translation. Part of the [.f3d import](f3d.md) notes; the
[import documents](../README.md#documents) list the other topics.

## Components

`components.rs` makes the dump's components and places them by the
occurrence tree before the replay:

- placements: the decoder's top-level `transform` (relative to the root)
  and nested `_f3d.local_transform` (relative to the parent), or an
  external dump's `transform2` (full path) made relative to the parent
  occurrence; cm become mm; grounded and hidden occurrences stay so (the
  decoder reads the light bulbs: [*Light bulbs*](f3d-appearances.md#light-bulbs));
- a component used several times comes in once and is placed by each
  occurrence: an occurrence is of the component its component object id
  (`_f3d.component_object`) names; only an occurrence without one (an
  external dump's) goes by the component's name. Components of one name
  are distinct (mitcad#3120: the eight parts of an imported terminal block,
  all named alike, came in as one component with eight occurrences, so the
  items of seven of them went to the root and the joints on them found no
  face; MitCad names them apart, `Name (2)` and so on);
- occurrences of components of other documents (`isReferencedComponent`:
  inserted parts, fasteners) are occurrences of empty components, one per
  component of each document, named after the item that inserted it
  (`Screw1`, `Component Insert2`: the decoder gives each occurrence item
  the occurrence it made), else `Inserted component` (mitcad#75). Their
  bodies are not in the file, but joints, captured positions and ground
  items name them. The report counts them apart (`external`). Once the
  replay is done, those documents' own files fill them where they are
  found (*Components of other documents* below).

The file has one timeline for the whole design; every item goes into a
component:

- an external dump names it;
- for the decoder, the component whose ASM blob the item's operation
  changed (`StoredGeometry::item_components`; each component keeps its
  bodies in its own blob, in its own coordinates), else the component that
  owns the item: every component has a list of its items (class
  `3A6D1E62`, `classes::FEATURE_LIST`, which refers to the component's
  feature manager), and the decoder writes the owner as the item's
  `component` and `_f3d.component`. A feature that changes another
  component's bodies than its owner's (the file's assembly context) goes
  where they are;
- sketches and construction geometry follow the first feature that uses
  them, unless their owner is placed elsewhere than that feature's
  component at that feature's point of the timeline (*Occurrence
  placements*): their geometry is in their owner's coordinates, so they
  stay in the owner and the feature gets a copy (*Across components*).
  One no feature uses goes into its owner;
- other items without an owner follow the next item with a component
  (else the one before);
- a definition goes where the bodies, sketches and construction geometry
  it names are when they agree, else into the item's component; a sketch
  whose owner is known goes on a face of its own component only.

**Components made from bodies** (`ComponentFromBodies`, mitcad#156). The
component is placed by the occurrence tree before the replay, like any
other. The item's state is the new component's first one (its
`_f3d.made_result_no`, [*The history as the reference*](f3d-history.md#the-history-as-the-reference)): the bodies that
state gives the new component, each the same solid as a body of the
replay's in the item's own component, move there by a
`component_from_bodies` feature in that component, whose component is
then the placed one (`Document::move_made_component`; the one the
feature made goes). The history of the item's own component keeps the
moved bodies as they were, though the design no longer has them there:
they leave its states from the item's on and the stored design
(`Oracle::retire`). Later features of the new component work on the
moved bodies. Before, the stored bodies stood in for the item, and the
moved bodies stayed in the root too (two copies in the design).

New-component operations become new bodies of that component. Fallback
base features are made per component, and the final comparison wants
every body in its component (a body left in another one is replaced
there). The report counts components, occurrences and items per component
(`components`) and names each item's component.

A component whose bodies are stored only in an `.smb` blob (no `.smbh`
history) has no features; its solids join the stored design unless one of
the last state's bodies is the same, and come in with the final
comparison. The `.smb` blobs of components with a history also hold
feature tools and sketch faces, which stay out. Occurrence items and
other assembly items change no body and are skipped (occurrence
placements come from the tree; *Items without a translation* below);
joints, as-built joints, joint origins and ground items come in as
MitCad's (*Joints* below).

**Across components.** MitCad's features work only on their own
component's bodies, so a feature of the file that changes another
component's bodies (the file's assembly context: a part cut by a sketch of
the assembly) goes into the component whose bodies it changes, and what it
uses of other components comes along:

- a sketch of another component is imported again into the feature's
  component, moved by the two occurrences' placements at the feature's
  point of the timeline onto a planar face of its component or a fixed
  construction plane, so it stays parametric (its dimensions keep the
  file's parameters); features at points where the placements differ get
  copies of their own;
- an extrusion up to a face of another component goes up to a fixed plane
  where that face's occurrence places it in the sketch's component at the
  extrusion's point of the timeline.

- a combine whose tools are bodies of another component than its target
  (a part cut by another part) goes into the target's component and
  takes those tools by their occurrence links (`tool_links`,
  `reference/solid-features.md`, *combine*; mitcad#104): the model reads each tool in its
  component and moves it by the placements at the combine's point of the
  timeline. Such a combine that consumes its tools lists body removals
  in their components instead of body records (`selections.rs`); the
  consumed tools leave their components. Before, these combines fell
  back (5 items of `MITCAD_F3D_CORPUS` and 17 of the backup corpus, all
  but one cuts keeping their tools); all now give their states.

These need each component placed once (one occurrence on the way from the
root); else the feature falls back. A feature that changes the bodies of
two components at once is one feature per component in the file (*Parts
of items, face profiles and sketch heights* below), each replayed in its
own component. Other features that work on bodies of two components at
once fall back: the base feature takes the item's history state in each
component, and later items continue parametrically.

**Occurrence placements.** The transform the file stores for an
occurrence is where the item that made it put it; joints, captured
positions (`Snapshot` items) and rigid groups after it move it without
changing that transform. The decoder reads the occurrence's placement
after each item that placed it (mitcad#81), so the file places an
occurrence at the end of its timeline at its last one (else at its last
captured position, else at its stored transform), and that is the
occurrence's own placement in MitCad; the captured positions also come in
as `capture_position` features at their points of the timeline
(*Joints*). The history's states are in each component's own
coordinates, so the matching does not depend on placements; only the
copies above do. Those take the placements the file has at the item's
point of the timeline (`Captures::placement_at`, mitcad#86): where the
items before it put the occurrence (else, without its placements, its
last captured position before the item, else its stored transform), not
where the occurrence starts in MitCad. Where a joint or a move places an
occurrence elsewhere at an item's point in the timeline than the
placements say, the copy does not follow it and the item falls back.
Joints come in only where they hold where the file places the
occurrences (*Joints*); occurrence moves are not replayed ([*Limits*](f3d.md#limits)).

Captured positions of joints' values (mitcad#2966, read since
mitcad#3003): a captured position made while joints were driven (often
joints of components of other documents) lists, before its placements,
`u32 m` joints' values, each `u32 k | k × value |` a reference to the
joint's state (a context reference where it is in another document) `|
ref placement | u32` (class version 4: the two references and the `u32`
first), a value `u32 | f64 | ref parameter or 00 | u32 | u32 code | f64
value | u8`; the placements follow as in any captured position (141-byte
entries with a matrix). Before, the count of joints' values was read as
padding, so the decoder gave no positions and the item came in as `its
positions were not decoded`. The import's trace (`MITCAD_IMPORT_TRACE`)
prints, per captured position that does not read, its bytes there and the
references after them (`decode: captured position …`), and per path a
position names that is not in the occurrence tree its object ids and
GUIDs (`import: captured position at …`).

The placements are given per path, in the root component. An occurrence
inside a component placed several times is one occurrence in MitCad (in
that component) but has a path per placement of its parent: each of its
steps is made relative to the parent's placement along the step's own path
at the step's point of the timeline (`Captures::path_steps`), and those are
its placements in the parent. Before, the last path's root placement was
taken as its placement in the parent, so every copy of the parent moved it
there: in a design of 20 copies of a part (each a component holding one
occurrence of the part's body component), all 20 bodies stood one copy's
offset away from their places (41 of the design's 113 occurrence paths
misplaced; none after).

## Components of other documents (mitcad#196)

A design can place components of other documents (inserted designs,
fasteners). The `.f3d` file of the design does not hold those documents,
and a multi-design package of such a design cannot always be made, so
their files are kept beside it: next to `<design> vN.f3d` a folder
`<design> vN.refs/` holds one `.f3d` per referenced document at the
version the design uses (`<name> v<version>.f3d`), for the whole tree of
references, and `references.json`, whose tree maps each document's
version id (the URN the design names it by) to its file (format:
`core/model-api/src/reference/import-export.md`, *Components of other documents in an .f3d design*).

**What the design stores about them** (the decoder's reading,
`core/import/SCHEMA.md` §5.2):

- The MetaStream's tail lists the external documents: per document a key
  (`u64`), two GUIDs (`str16`), the URN (`str16`,
  `urn:…:fs.file:vf.<id>?version=N`), a GUID (`str16`) and a `u32`.
  References into another document carry the key: `01 id [str8 guid] 01
  key 00 str8(guid) 00`, where `id` is the object's id in *that* document
  and the GUID names its class.
- An occurrence (`CE2913AA`) of a component of another document refers
  to the component that way: the root component of the other document
  (its `id` there). The reader took such a reference only when the id
  happened to be an object of this design as well (a root component has
  the same small id in many designs), so occurrences whose component id
  was none of the design's own were missing from the occurrence tree (one
  of five in the first design looked at). The reader now takes it by the
  key and the class GUID alone. The transform after it is the
  occurrence's placement, as for any occurrence.
- The occurrence object carries GUIDs (`str16`); the paths of captured
  positions and relationships name each level by one of them
  (`path_guids`). A level inside a component of another document is an
  occurrence of that document, named by a GUID its own occurrence object
  carries in its own file (checked on a bearing whose balls' positions an
  assembly captured).
- The external document's first GUID is in the objects of its
  occurrences too; the last one is one of the GUIDs the referenced file's
  `Manifest.dat` lists (the same for every version of that document in
  the files read), which tells the file without its name. The design
  stores no name of the document.
- Joints, as-built joints and relationships name occurrences of these
  components as of any other; their geometry inside such a component is
  named through the key as above.

**The import.** The caller (`mitcad-ffi`, `f3d_references.rs`) first finds
each document's file (`reference_folder.rs`: a file given for it; the
reference folder next to the design or one given, by `references.json`,
else another version of the same document there with a note; another
design of an `.f3z` package, see below; a `.f3d` of those folders whose
manifest lists the document's GUID, never the design's own file; last,
mitcad#3539, a `.f3d` of the design's own folder that is the document
itself: its manifest lists the GUID and its own design refers to no
document of that GUID, of several the one named for the version the
design uses, and none that lists all of another one's GUIDs and more;
several left are no match, and the design's own file and those being
imported around it are never taken) and imports it. An assembly and its
documents side by side in one ordinary folder (no reference folder, no
`references.json`) come in without a folder given, and the listing
before the import (`reference_folder::list`) follows the same rules per
design, so it asks for exactly the documents the import misses. A design opened from another design's reference folder (an
inserted sub-assembly's file) has no reference folder of its own: the
folder it is in is searched as one when it holds a `references.json` of
the reference format, whose tree lists the sub-assembly's documents too
(mitcad#3120; before, all of them were missing and every position inside
them left out). The design that folder was made for (its tree's root,
which names no file) is the file beside the folder, `<design> vN.f3d`
next to `<design> vN.refs`, of the version the tree gives it: a derive of
the design opened from the folder that was made in that design finds its
placement in that design's occurrence tree (mitcad#4004; before, the
derive had no placement and took the file's bodies). It imports each found document on its own with the
same options and its own references (the same folders; a document that
refers back to one being imported is not imported again; 16 levels at
most), before the design is replayed. Each document (file and design) is
imported once per import: the documents imported so far are shared by
the imports of the documents it refers to, so a document placed by
several occurrences, or referred to on several levels, is replayed once
and copied from that import for each of them (mitcad#229).

**Packages.** An `.f3z` package holds the design and the documents it
refers to, one `.f3d` per design. `Manifest.json` names the root design
(`{"root": "<file>.f3d"}`; imported when no design is chosen, else the
one with the longest timeline), and `DesignDescription.json` lists every
design with the URN designs refer to it by (`about`, with its version),
its `.f3d` in the package (`relativePath`) and its document's name
(`friendlyName`, `displayName`; `mitcad_f3d::design::package`). A
reference not given a file is resolved through that list before the
reference folders (the exact URN, then the same document at another
version, with a note), and the occurrences take the document's name
from it. Without the list the design of the package whose `Manifest.dat`
lists the document's GUID is taken (of several, the one listing the
fewest GUIDs), but never the root design or a design being imported:
an assembly's `Manifest.dat` lists the GUIDs of the documents it refers
to as well as its own, so the first design listing the GUID was often
the assembly itself (a root assembly with four fasteners replayed four
times, its bodies placed for three of the fasteners).

The replay places each occurrence of such a component as an occurrence
of an empty component (*Components* above), records them (`ComponentReport::inserted`, with the document's URN and
GUID), the GUIDs of all occurrences, and the captured positions whose
paths go inside them (`positions_inside`); then, before its first item
(`prefill.rs`), `references.rs` copies each imported document with its
history into the component standing for it
(`Document::fill_component_copy`, named after the document). Occurrences
of one document share a copy where the captured positions arrange their
insides alike (every inner occurrence either placed the same by the
positions of both, or placed by neither: each level's placement is
compared in the occurrence's coordinates, with the document's own
placement where only one has a position, `split_variants`); the others
get a component of their own, made for them first
(`Document::give_occurrence_own_component`, `place_other_component`), so
each arrangement has its own copy. Components placed more than once
inside a copy (a bearing in an assembly) have one set of inner
occurrences: where the positions put one of those differently by
different paths, the occurrence of the later path gets a copy of its
component (`Linker::separate`, `Document::make_unique`, which copies the
component with its features and the components inside it) and the
positions then name the occurrences of the copy (a GUID names one
occurrence per copy, `ComponentReport::occurrence_guids` lists them; the
one whose parent the path is at is meant).

These copies share what nothing makes differ (mitcad#4905): a second
arrangement's component is filled from the first one's copy
(`Document::fill_component_sharing`), and `Linker::separate` and the
contexts below copy with `Document::make_unique_sharing`. Both copy the
level itself and place the components below it as they are, except the
components that must differ (`Linker::copy_also`): those the captured
positions place or the design hides occurrences in (`touched`), those
holding a body the design names without a context (`_f3d.stored`, found
in the first copy and through the one path to it), everything of a
document whose entities it names without a context otherwise (`Named`),
the components at a reference's placement (contexts), and any component
whose features read outside it in their last evaluation (an assembly
read, a Position, an occurrence placed above it), are linked, made or
given bodies by a feature, or have features after the marker
(`core/model/src/document/shared_copies.rs`). Before, each arrangement
and each separated occurrence copied the whole document below it, and
every copied feature was evaluated again in the design although the
document's own import had just evaluated it on the same inputs (the
filling took 183 s of a 312 s import of a design with ten documents, an
offset of one document evaluated four more times at 7.7 s each). With
`MITCAD_IMPORT_TRACE`, each fill from another copy, each separation and
each copy for a context says how many features it copied.

Of a body the design names without a context, only the first copy's
component must keep its one path (mitcad#4979): a reference without a
context is found on the first copy's body (`Importer::external_body`),
so the components holding the other copies' bodies are shared like the
rest, unless an item names the same body with a context too
(`Named::with_context`, `named_body_owners`), whose links may need the
one path to each copy's. Once the copies are made, the trace says how often
the design evaluates each document's features (`Linker::trace_evaluations`):
`document <name>: <n> features, <k> of them evaluated more than once`,
each of those with its count and why its component is copied
(`Document::sharing_blocker`: a rule of the copies above, or a feature
that reads outside its component, by name), and the components each rule
of `Linker::copy_also` names.

An entity of a document named without a context other than a stored body
(a face, an edge), or a stored body no copy has matched yet, is looked
for among the bodies of every copy of the document in their components'
coordinates (`Document::scope_bodies`). Until mitcad#5053 the code using
the match took the one path to the component it was found in (`paths_to`
with one path in `ops.rs`, `features.rs`, `sweeps.rs`), so everything of
such a document was copied whole. Now those documents' copies share like
the others': the linker notes the occurrences its copies make
(`Linker::fill` from another fill, `Linker::separate`, the copies for a
context; not the fills' own), and a component the copies share is placed
in each copy by such an occurrence, where a whole copy placed a copy of
it. Of its paths, the one made of none of them is the path it had before
it was shared, the original's, whose bodies come first among the copies'
and which a whole copy left in place (`Linker::original_path`). The
lookups note it as the path they found the entity through
(`Importer::hint_path` for a reference the import knows no occurrence
of), and the users of the match take the noted path, else that one, else
the component's only path (`Importer::seen_path`: the links of a
combine's tools, of a construction plane, a primitive's face, a profile
face's projection and its sketch plane, a copy and paste from another
component). A component placed on several paths without a copy's
occurrence (placed more than once in the file) has no such path, as
before. The trace names those documents: `copies keep no component of
their own for document <GUID>: its entities named without a context are
seen through the original's path`. A sketch (or another feature) whose
link to a sibling component's geometry runs through the frames above
both, as every link of the import does from the root, no longer counts as
reading those frames (`Document::sharing_blocker`): the placements of the
part of its two paths both share cancel out of the link's transform, so
the component that places both parts is shared like the rest
(mitcad#5053; before, a bearing's retainer that projects its ring's edges
was copied with each frame that placed the bearing).

A component the captured positions place occurrences in must differ only
where the copies place them differently (mitcad#5174). Before, every such
component was copied wherever a copy was made, as its `capture_position`
features would move the occurrences in the original too. Now
`Linker::copy_also` names only those whose paths' plans differ
(`inside_plans::placed_apart`): the positions are read as the positions
plan reads them (`plan_inside`: each level's placement in its parent,
relative to the levels above as the earlier positions put them, at each
position's point of the timeline), but along each path from the root to
the component on its own, as if every level on it were a copy of its own.
Each path's plan gives, by timeline index and occurrence, the placement
in the component and whether it waits for the end of the timeline rather
than coming in at its point (a joint after it, or the file moving an
occurrence above it, as `Linker::place_at` leaves it). A path the
positions do not pass leaves the occurrences where the other document
has them, so it differs from one they pass. A component whose paths all
have the same plan is shared: its one set of `capture_position` features
places the occurrences where each copy's own would. The outer placements
are read before the fills for this (`Importer::outer_steps`), and a
second arrangement not filled yet is read through the component it is
filled from (its paths then lead into that one's). The copies made for a
reference's context follow the same rule (`Linker::copy_also_for_contexts`,
mitcad#5339; before, they named every component the positions place
occurrences in). They are made once the positions are planned, so the plan
does not name the occurrences of what they copy, which stay where its last
placements put them all through the timeline; a shared component keeps the
original's occurrences, which the plan places at the positions' points
alike on every path, the copy's path included, and at the end where a
copy's own would be. Such a copy still copies the components at the
reference's placement (the occurrences the reference is in): one of them
that the positions place alike is the case where the reference itself
needs the copy, and the trace names the reference and the occurrence
(`keeps a component of their own for reference …`). Before, the trace also
counted the components placed alike elsewhere as kept for a context,
although a copy only copies what is below the occurrence it makes unique:
on the ten-document design of `cli.f3d_relationship_slides_inside_copy`
each of its five copies for a context copied only the referenced level
(4 to 10 features), and the 25 repeats counted for a context were made by
the fill of a second arrangement. The trace lists the components the rule kept copied, with
their copies (`copies keep a component of their own for the positions
inside`), and those it let the copies share (`copies share the
components every copy places the occurrences in alike`). It also lists
them by why the copy that made them kept them (`copies keep a component
of their own as …`: the positions inside place occurrences in it
differently along its paths, the design hides occurrences in it, or a
copy for a reference's context needs it as a reference is in it), and a feature evaluated more than once whose component a rule of
`copy_also` keeps names that rule (`must differ (a rule of copy_also:
…)`), so that a design's trace shows which of them keeps its repeats. On
the ten-document design of `cli.f3d_relationship_slides_inside_copy`
the first round of this sharing left the count at 288 repeats, 155 of
them kept by these rules; the test prints them by rule. Since
mitcad#5363 the test holds both numbers exactly (288 and 155, with none
counted for a reference's context after mitcad#5339): a count above
fails as before, one below fails with the number to lower the cap to.

The occurrences inside start
where the design's captured positions put them: each path's levels
inside the document by their GUIDs, each placement in its parent worked
out from the placements the earlier positions gave the levels above it
(a position names the levels it moves and leaves those it does not), the
last one where the paths agree, and every placement kept for the items
between (`Captures::placement_at`). The captured positions come in as
`capture_position` features at their own points of the timeline, with
the design's captured position that lists them (`Linker::place_at`,
mitcad#4025: before, they came in at the end, and the items between were
replayed with the occurrences inside where their own documents leave
them: a threaded rod inside a frame document stayed 20 mm from where the
design's positions have it, and the relationship rows making parts
concentric with it were left out); those of no captured position of the
timeline (the design's own paths through the copies) come in at the end.
A position's placement in its parent is read relative to where the file
has the design's own occurrences above it right after the captured
position's item (`Captures::placement_after`, `Linker::set_outer`),
where the same captured position does not list them itself. A position
comes in at its point only while the file leaves those occurrences where
they are and no joint of the design comes until the occurrence inside
is placed again (by a later captured position, or by the design's paths
at the end; `Plan::not_at_point`): in the file a joint leaves the
occurrences inside a component of another document where that document
has them, and the file tells nothing of where the occurrence inside is
once the one above it moves; the position then comes in as before, the
occurrence inside where its last placement puts it all through the
timeline. Relationships, as-built joints and rigid groups keep the
positions inside (a frame assembly's rows hold with a threaded rod
inside the frame document where the captured positions before them put
it). A board inside a driver document came in 215 mm off the joint right
after its position (read where the driver is at the end, turned by 90°,
and placed at its point although that joint moves the driver), and a
cage inside a wheel's side assembly 1 mm off a joint three items after
its position; both joints hold in the file only with them where their
documents have them, as the design's paths have them at the end. It is
all one undo step with the import.

**Occurrences moved by a part inside them (mitcad#1892).** A joint whose
side is on a part inside an inserted design (the valve servo design: the
servo's output horn jointed to the holder's face) moves the whole
occurrence, but the file keeps no placement of the occurrence's own path
after it: it keeps one placements object per path through the occurrence
to each occurrence inside it, the levels inside named through the key
(`01 id 01 key 00 str8(CE2913AA…) 00`, the occurrence's id in the other
document's file), and the occurrence's own object has only the item that
inserted it. The decoder took those paths for the occurrence's own (the
levels inside were invisible to it), each overwriting the one before, so
the occurrence took the placement of the path to the last part inside: the
servo landed turned and away from the holder by that part's placement in
the servo design. The decoder now gives them apart
(`_f3d.inside_placements`, SCHEMA.md §5.2), and the replay, where it has
the document's file, takes each path's placements with its inner levels'
placement in that document taken off (the document's import gives its
occurrences by their object ids, `ComponentReport::occurrence_objects`)
as the occurrence's own placements (`references::outer_placements`; the
paths agree in the designs read; where they part, the placement most of
them give). Without the document's file the occurrence keeps its own
placements: its component is empty then anyway.

The replay matches the design's own history, which holds none of the
copies' bodies, so while it runs the document's body view leaves the
filled components (and the components inside them) out
(`Document::set_import_scopes`, `refs::bodies_for`): matching, the final
comparison and the fallbacks see the design's own bodies only. What the
design names in another document is looked for among that document's
bodies (its `_f3d.document` GUID): the reference resolution in `refs.rs`
takes the bodies of the scope. So the items that name things inside the
copies find them as they find those of any other component:

- **Joints, as-built joints, relationships, grounded occurrences.** A
  path level inside another document is an occurrence of that document,
  named by a GUID (`Importer::occurrence_path`); a side whose frame lies
  on the copy's faces and edges goes on them (with the frame override
  where it does not), else on the copy's origin (a joint) or fixed
  geometry (a relationship) as before, counted as sides on a component of
  another document. A rigid group whose members are all inside one
  occurrence has nothing to join (it says so); without the document, a
  member inside it counts as in the occurrence of its component in this
  design (mitcad#3923), so a group of members all inside one such
  occurrence says that too, and one inside several joins those.
- **Bodies, faces and edges of another document named by an item**
  (decoder: *Entities of other documents* in SCHEMA.md). A body is the
  body of the copy that matches the stored body the decoder found in the
  other document's history (`_f3d.stored`, the other import's
  `bodies[].file`; `ComponentReport::external_bodies`, one per copy): a
  combine whose tools are bodies of another document
  (`Importer::external_body`) takes them by their occurrence links like
  any tool of another component. A face or edge is found by its geometry
  among the scope's bodies, so extrusions up to or from faces of other
  documents' bodies and planes on them find the copy's face.
- **Which occurrence.** A document placed more than once has an
  occurrence per placement, and the file names the entity by its names in
  the document only; what tells the occurrence is the placement of it that
  the reference's slot carries (`_f3d.context`, SCHEMA.md). Once the
  components are filled, `focus.rs` finds for each such reference the
  occurrence path of the design whose placement at the item is that
  (before the item or right after it, the design's own occurrences as the
  captured positions have them there, those inside the copies as the
  positions that placed them did): the reference is looked for among the
  bodies of that occurrence's component
  (`Document::set_import_focus`, `refs::bodies_for`), and the links of
  the features that use the body (a combine's tools, an extrusion's
  objects, a plane's faces) lead through that path, not through the
  component's only path. Where one item names two occurrences that share
  a component (a plane between the end faces of two copies of one bar),
  the later one gets a copy of its own (`Document::make_unique`), so that
  the body each reference is found on tells the occurrences apart.
  The joints, as-built joints and other features of the outer components
  whose occurrence paths lead through an occurrence given a copy then
  name the copy's occurrences and geometry after it, and the copy's
  features go before the first of them in the timeline (mitcad#2705).
  Before, the joints that came in with a filled document kept the
  original's inner occurrences after the copied level, so their paths went
  through the copy into the original and they failed on recompute (15
  joints of a reported package: three into the copies of a bearing
  assembly, twelve as-built joints of its planetary gear sets).
  Documents that share a GUID are told apart by the decoder the same way
  (`resolve_external`). A reference that no occurrence is at (the
  occurrence is inside a document the design does not name, or the file
  has it moved since) is found as before. A construction plane whose face
  reference carries no such placement, on a face of a component placed
  more than once, is tried with its links through each of the
  component's occurrence paths (at most 16) and kept in the one where it
  lies where the file has the plane; an offset plane's face is also
  looked for among the planar faces of every placed body of the other
  components (the copies of other documents too, as for sketches on their
  faces), where the design places them, within the import's geometric
  tolerance (mitcad#3988: a plane offset 205 mm from a face of a frame
  placed twice came in as a fixed plane, its links refused because the
  frame is not placed once, and the face looked for in the frame's own
  coordinates).
- **A plane between faces of components.** A construction plane's
  definition takes faces, edges and vertices of other components' bodies
  through `links` (`reference/construction-measure.md`, *construction_plane*; one link per body,
  as an extrusion's `object_links`), so that a midplane between two
  placed faces is made in the plane's component's coordinates where the
  design places them, and follows when they move; before, such a plane
  stayed a fixed plane.

**Not found.** A document whose file is not found leaves its components
empty, as before; the report lists it (`missing`, or `skipped` where the
user declined to give it) and a warning names it. The application asks
for each one with a file dialog naming the document (its name where a
reference folder gives one, else the design's, and its version), whose
Skip leaves it out; a chosen file's folder is searched for the others
([app/COMMANDS.md](../../../app/COMMANDS.md), *Files*). `mitcad-cli
import-f3d` never asks: `--references DIR` adds folders,
`--no-references` leaves the components empty (and the things inside them
as before: joints on the origin, sides inside left out).

**The report** (`references`): per document its URN, name, version,
file and how it was found, `status` (`linked`, `missing`, `skipped`,
`failed`), a note, MitCad's components, the occurrences, its own import's
items by outcome and its own references; `components.linked` counts the
occurrences filled, `components.placed_inside` the captured positions
inside them that placed copied occurrences.

**Tests.** `mitcad_f3d::testreferences` writes a synthetic assembly that
places a part once and a sub-assembly (which places the part) twice, and
its reference folder; `core.f3d` reads its occurrences and documents,
`core.import` the folder's lookups, the filling on the mock kernel (a
two-document dump with a captured position inside the part), a joint
inside a copy translated in place, and a combine whose tool is a body of
the part, the occurrences of a part that the positions arrange
differently (a copy each), a component placed twice inside a copy whose
inner occurrences the positions place differently (a copy of it, the
pins where the file has them), a tool read through the occurrence its
context names, two occurrences named by one item (a copy each), and a
removal that names a cut's first record (the new piece, not the target),
`core.f3d` the slot's placement and the choice among documents that
share a GUID, `core.model` the import scopes, the operations that give an
occurrence a component, make it unique, or place another one, and a
construction plane between faces of components, and
`cli.import_f3d_references*` the import from the folder, without it (the
documents missing), from a folder given (found by their GUIDs) and
with the documents beside the assembly (mitcad#3539,
`cli.import_f3d_references_beside`; `app.import_f3d_references_beside_worker`
the application's listing and import of it agreeing on the files;
`core.import` the files of the folder that are not the document), and
`app.ui-windows-references` the application's dialogs (skipped, then a
file chosen whose folder holds the other), `app.import_f3d_package_worker`
the application's import worker on a package (its linked documents and
placed bodies in the design it writes) and `app.ui-windows-import-package`
the same package opened in the application on Windows, with the import's
question answered (mitcad#2703).

**Corpus counts.** The 53 designs of the backup corpus that have a
reference folder next to them, imported one by one (release build; the
counts of a run without references of the same build first, then with the
folders; 128 referenced documents linked, 2 not in their folders):

| | without references | with the folders |
|---|---|---|
| items parametric / partial / fallback / skipped | 2089 / 49 / 196 / 633 | 2126 / 47 / 187 / 607 |
| captured positions inside other documents' components left out | 1794 (in 20 items) | 0 placed inside the copies: 385 |
| of them, left out because occurrences of the component put the occurrence in different places (one copy for all) | | 0 (112 in one design before a copy per arrangement) |
| components made for occurrences arranged differently, copies of components placed twice inside a copy, copies for occurrences one item names | | 9 (in 5 designs) |
| joints with a side on the origin of an empty component | 31 | 0 (on the copies' geometry) |
| relationship rows with a side inside a component of another document, left out | 61 | 0 |
| relationship sets / their rows translated | 54 / 76 | 67 / 91 |
| joints skipped | 40 | 29 |

All designs import without an error and with their final bodies as
before. What the folders gave: the 4 combines whose tools are bodies of
another document, 2 planes and 2 extrusions on faces of other
documents' bodies, joints, relationships and rigid groups inside the
copies (as joints where they hold where the file places the occurrences,
else as as-built joints or constraint rows left out with the reason).
What the copies per arrangement and the occurrence a reference is in gave
on top: the captured positions of designs that place one assembly six
times, or twice, each arranged differently inside, are placed (273
positions placed inside the copies of one design, 26 before), the
midplane between the end faces of two occurrences of a bar is a
parametric plane (it was a fixed one), and the removal after a cut that
splits its target takes the new piece: the fillets after it are
parametric (2 designs; the two bodies of the cut were counted target
first, the file counts the new piece alone). The rest, with the cause:

- Rows and joints that do not hold where the file places the occurrences
  (87 rows): the placements of occurrences inside a copy are known only
  where a captured position names them.
- An assembly of printed circuit boards names 201 of its inner
  occurrences' positions by GUIDs that no stream of the board's file
  holds (checked as text and as bytes in all of the file's streams and in
  the design's other referenced files; they stand in the assembly, its
  earlier versions and another design that embeds it): 29 of the 189
  GUIDs of the board's components are the second GUID of an occurrence of
  the board, the others name nothing the board has, and of those 157
  positions only 18 put an occurrence where one of the board's
  components is (140 do not; the board is dense, so a few millimetres of
  tolerance would pair many by chance). The assembly's positions are
  from a state of the board that the referenced version does not have, so
  they stay left out ("the other document does not have it").
- Planes and extents between faces of components of other documents
  where the file's slot carries no placement that matches an occurrence
  (an occurrence of a document the design does not name, or placed in the
  file by a step the import does not follow): found as before, among all
  the copies' bodies.
- Derived designs: their items are decoded and translated since
  mitcad#324 (*Derived designs* below); the derive items of the design
  that names a document no occurrence places bring no entities.
- Primitives placed on a face (cylinders, spheres): the placement is not
  decoded in any design.
- Two designs of an enclosure whose documents are placed once each keep
  two extrusion joins that change the bodies of two of the design's own
  components (a lid and a base): the replayed result has other faces in
  both components than the file's state, so they fall back. They name no
  entity of another document; the fix is in the extrusion, not in the
  references.

### A grounded occurrence placed along the paths inside it (mitcad#2449)

A reported assembly package grounds its shell, a component of another
document that holds the robot's frame parts (21 occurrences), and the
file keeps the shell's placement only along the paths inside it, as
*Occurrences moved by a part inside them* above describes: the shell's
own object has the identity its insert gave it, the paths give it a
move of 53.015 mm ((0, 1.856, 52.983) mm), which the shell's own file
does not have. The placements worked out from the paths were left out
for grounded occurrences (`captures::read_steps`: MitCad does not move a
grounded occurrence), so the shell stayed at the identity and every part
in it was 53.015 mm from where the file and its STEP export have it.
Now an occurrence placed along the paths inside
it takes that placement even where it is grounded
(`Captures::worked_out`; the import frees it for the move and grounds it
again); a grounded occurrence the file stores a placement of keeps its
stored one. On the package the shell's parts are now where the STEP
export has them (889 of its 3534 solids have a body of the import within
0.1 mm, 872 before). Most of the rest are in three assemblies of an
older file layout and in the printed circuit boards' inner levels: those
assemblies (written by builds 2.0.7463 to 2.0.9305) keep no external
documents in the MetaStream's tail; their occurrence objects name the
other document's component as `01 | u64 id | 01 | u32 0 | str16 GUID |
00 | str8 class GUID | str16 role GUID | 00`, the role GUID being the
one the file's `RedirectionsStream.dat` gives the referenced file
(`references[].properties.neutronRole`, with the designs' URNs), and
their transforms lie further in the object. The decoder read neither,
so those occurrences had no document and the assemblies came in empty
(read since mitcad#2492, next section).
Test: `core.import`
(`a_grounded_occurrence_placed_along_paths_inside_it_takes_their_placement`).

### The older layout of references into other documents (mitcad#2492)

Designs written by builds up to 2.0.9305 (in the reported package: three
assemblies placed by the top design or its shell, and the assemblies
inside them) keep no external documents in the MetaStream's tail. A
reference into another document carries, where a later design has `01 |
u64 key | 00 | str8 class GUID | 00` after the object's id, `01 | u32 0 |
str16 document GUID | 00 | str8 class GUID | str16 role GUID | 00`: the
document GUID is the one the referenced file's `Manifest.dat` lists (a
later design's `document_guid`), the role GUID the reference's
`neutronRole` in the file's `RedirectionsStream.dat` (a later design's
first GUID of the external document; the stream maps it through the
reference's `relativePath` to the design's `versionUrn`). An occurrence
object names its component twice that way, the second time followed by
its transform flag and matrix, as an occurrence of a later design does.
Some objects of later designs keep a few references of this form beside
the MetaStream's documents.

The design streams now carry the redirections (`DesignStreams::
redirections`, `stream::redirections`), and `Segment::redirect` gives
each role an external document: the MetaStream's own one whose first
GUID is the role, else a new one with the role's URN, the document GUID
and a key made of the role's first 16 hex digits. `context_ref_at` reads
the older form through that key, so everything that reads references
into other documents reads them in these designs too: the occurrences
with their documents and transforms, the placements of paths that go on
inside them, the joints' and relationships' sides inside them. A role
neither the MetaStream nor the redirections name stays unread (in the
package: a few references of face and body records, none of an
occurrence). Test: `core.f3d-design`
(`older_references_into_other_documents_through_the_redirections`, on
synthetic streams).

On the package this brings every solid of the STEP export a body of its
volume and places the electronics stack (1473 of 3534 solids within
0.1 mm, 889 before). Two placement faults showed under it:

- **An occurrence two levels below a component placed several times.**
  A printed circuit board places one sensor module six times; each module
  holds two sub-boards, each with its packages. The packages' placement
  in their sub-board was worked out as their path's placement less the
  sub-board's placement in the module only: `captures::parent_world` took
  the module, which has no one placement in the root, for the root, so
  the first module's placement stayed in, turned by each module's own
  (every sub-board's parts 52.39 mm off in the plane and 1.6 mm up, in
  the board's own import already). A level placed several times on the
  way up now leaves the parent's placement unknown (`parent_world`,
  `Captures::parent_world_after`), and the occurrence takes its step
  relative to its parent along the step's own path, as an occurrence
  directly in such a component does. Test: `core.import`
  (`an_occurrence_below_a_component_placed_twice_keeps_its_place_in_its_parent`).
- **Levels inside a copy that the design places otherwise than the other
  document.** The top design turns the lift arm inside the shell it
  places (28.8 degrees where the shell's own file has 7.3), and an older
  assembly places the wheel's second bearing on the axle where the
  wheel's file stores it 103 mm away; the file keeps those placements only
  in the paths it stores through the occurrence (`_f3d.inside_placements`,
  mitcad#1892), which gave only the outer occurrence's own placement
  (`outer_placements`). Each such path's last placement is now a position
  inside the copy (`references::inside_positions`), its levels named by
  the GUIDs the other document's import gives the occurrences its object
  ids name, placed as the captured positions inside are (`plan_inside`,
  a `capture_position` feature in the copy's component after the
  timeline, `INSIDE_PLACEMENTS_INDEX`); a path whose last level is where
  the other document has it already makes none, and a grounded level
  moves there after the timeline by a Move feature (since mitcad#2731,
  below; a captured position of the timeline still leaves it out).
  Levels further down than the other
  document's own occurrences (a path through the shell into the lift
  arm's parts) are not resolved: their object ids are another document's.
  Test: `core.import`
  (`the_paths_through_an_occurrence_place_the_levels_inside_its_copy`).

The joints the top design keeps as as-built joints (31) do not hold
although its own occurrences are where the STEP export has them (offset
0): their sides are read wrong, not the placements (left for a ticket of
its own). The older assemblies' own joints (class version 3) are left
out ("its motion was not decoded"); their parts are placed by the
placement histories. Some packages of the boards are where the STEP
export has them but with another volume (0.394 mm3 there, 0.966 mm3 in
the file's body), so they do not count as placed.

**Measured, and the levels more than one document deep (mitcad#2528).**
The check of those fixes placed 2948 of the 3534 solids (1473 before), with
11 fallbacks in all documents, the same with four threads and with one;
the package's script recorded that state (then as the ctest
`cli.f3d_reported_package`, a diagnosis run by hand since mitcad#2738).
Against the run before the
fixes, the boards' sensor modules and the lift system's own parts came to
their places, and two groups left them: the board inside the electronics
stack (its printed circuit component, 224 solids, all 10.8 mm off: 4, 4
and 9.16 mm) and the lift system's four bearings (64 solids, turned 36.1
degrees with the lift system). Both are levels more than one document
deep: the board document inside the electronics stack, the bearing
document inside the lift system inside the shell. The documents in
between had them right in the world only because their own placements
had come out wrong the other way: the board's file keeps its printed
circuit component at the board's origin, the paths the stack stores
through the board put it 4, 4 and 9.16 mm from there, and
`outer_placements`, taking the paths' placements less the board's own
for the board's, put the whole board there (in the run before the fixes
the board's own occurrence was 10.8 mm off and its printed circuit
component where the STEP export has it). Once
mitcad#2492 placed the board and the lift system where the top design's
paths put them, their levels inside moved along, while the top design's
paths to those levels (which name them by the object ids of the board's
and the lift system's files) were not resolved.

Each import now keeps its occurrences by their object ids with the GUIDs
it names them by and, for an occurrence whose component was filled from
another document, that document's in turn
(`ComponentReport::object_guids`, `references::ObjectGuids`, handed on as
`Referenced::object_guids`). `inner_guids` follows a path through them:
past a level filled from another document, the next ids are that
document's, and so on down; the GUIDs name the copies' occurrences, as
`occurrence_guids` knows the copies of the documents filled in. A path
whose last level the other document has where the file has it still makes
no position, unless a level above it on the same occurrence moves (then it
would move along). Test: `core.import`
(`the_paths_more_than_one_document_deep_place_the_levels_there`, three
documents on synthetic dumps).

What the check left, by group (the STEP solid against the import's body of
the same occurrence path):

- **The blade assembly's line sensors** (224): the sensor boards inside
  both line sensor assemblies, 23 to 179 mm off, and their connectors 42
  to 62 mm, each copy by its own offset; levels two and three documents
  deep inside the blade assembly's copy (the sensor line assembly inside
  the line sensor, its boards). Whether this change resolves them is for
  the next run.
- **The geared motors' planetary gears** (34): the sun gear 2.78 mm off
  along the motor's axis in both motors, the planet gears 0.10 to 0.72 mm
  (turned about their own axes), the input gear 18.9 mm; the planetary
  assembly keeps 14 joints as as-built joints whose sides do not hold
  (mitcad#2530). Cause not established.
- **The wheel assemblies** (20): the wheel shaft 6.0 mm off (along the
  assembly's axis), the old wheel system 44 to 50 mm, the side assemblies'
  parts 6 to 12 mm and, in the second side assembly of each, 47 mm more
  (the second side assembly's parts are where the first's should be);
  the wheel's parts, two documents deep, 70 to 141 mm (the second bearing
  141 mm). In the top design these are levels two and three documents
  deep, which this change resolves where the top design stores the paths;
  not measured yet. The wheel's own file inserts the second bearing and
  places it with a joint after the insert (`Assemble4`); its import
  leaves its four joints out (the older joint class, mitcad#2530), so the
  bearing stays where it was inserted unless a path of the design above
  places it. Whether the bearing's placement steps after that joint are
  read was not checked: the wheel's file is of the older layout, and no
  dump of it with the current decoder was made.
- **One board's package bodies** (18): in the second sensor plate the
  ten 0402 capacitors have the 0603 resistors' body (0.966 mm3, 0.95 by
  1.7 mm) and the two 0603 resistors the capacitors' (0.395 mm3), each at
  the STEP solid's place within 0.001 mm; the STEP export and the other
  boards have them the right way round. The import is wrong: the bodies
  of two package components of that board are swapped (likewise six
  connectors one level down, 0.739 against 0.389 mm3). Cause not
  established.
- **Two connectors of the motor drivers** (2): the import's body is at the
  place and of the size of the STEP solid, with no volume (an open shell).

**Measured after mitcad#2528 and mitcad#2530 (mitcad#2556).** The check of
both (dev 8893f3948, the import with four threads and the serial one giving
the same design) placed **3490 of the 3534 solids** within 0.1 mm, every
solid with a body of its volume; 10 items fall back in all documents; of the
top design's joints one does not come in as a joint (Assemble5, kept as an
as-built joint; Assemble6 and Assemble52 hold), and 95 joints of the
package come in as joints (32 of the top design's). The electronics
stack's board, the blade assembly's line sensors and the lift system's
bearings are where the STEP export has them. What was left, by group:

- **One board's package bodies** (18): the cause was the key that links
  the history blobs (`.smbh`) to components. The design streams link only
  the `.smb` blobs to their components, and every package component of a
  board has its own `.smb`/`.smbh` pair; where the timeline's items do not
  tell which history is whose (a board's packages have no items), a
  history blob goes to the component of the `.smb` blob that holds the
  most of its bodies (`StoredFile::link_by_bodies`), bodies being told
  apart by their numbers of faces, edges and vertices and the sum of their
  vertices (`body_key`). The capacitors' package (1.1 by 0.6 mm) and the
  resistors' (1.7 by 0.95 mm) are both 0.6 mm high, of the same topology
  and symmetric about their origin in the plane: the same counts and the
  same vertex sum (0, 0, 16.8) mm. Every such history blob matched every
  such component alike, and the first pairing in order gave the resistors'
  history to the capacitors' component and a capacitor history to the
  resistors' (the board's own import has them swapped too); the two
  connector packages one level down (1.0 by 1.0 by 0.4 mm, other
  footprints) the same way. The key now also sums the squared coordinates
  (each rounded to 0.1 µm, summed as integers, so the vertices' order does
  not matter): 9.05 against 23.44 mm² in x for the two packages. The same
  key decides which `.smb` bodies of components without a history are the
  same as a history state's (`history_less_bodies`), where a collision
  could leave a body out. Test: `mitcad-import-replay`
  (`core/import-replay/src/f3d_stored.rs`, `core.import-replay`,
  `the_body_key_tells_symmetric_bodies_of_one_height_apart`; mitcad#4444).
- **The wheel assemblies** (20): two deviations, both in the placements
  the top design's paths give the levels inside its copies
  (`inside_positions`, the positions at `INSIDE_PLACEMENTS_INDEX`). First,
  both copies' wheel axes (the line through the wheel shaft, the cage
  shafts, the bearings and the older wheel system, all of whose centres of
  mass lie on it) are 6.000 mm above the STEP export's in world z (24.5
  against 18.5 mm), in both copies alike; where the parts lie about the
  axis cannot be told from centres of mass on it. The wheel assembly's
  own placement in the top design and the positions inside agree on that
  axis, so the paths the file stores put it there; whether the file's
  stored placements are older than the state its STEP export was made in
  (a joint the export solves) needs the top design's dump of those paths.
  Second, the position of the second side assembly in each copy places it
  at the top design's origin (the copy's placement after the position is
  the identity in the first copy, a 70 mm move along z in the second), so
  its side part, grounded inside it, lies near the origin (98 mm from the
  STEP solid) and Assemble5's side one, that part, is 136.6 mm from side
  two. The wheel's own parts (two documents deep) are 17 to 89 mm off and
  its second bearing 25 mm. Causes not established: which placement each
  stored path ends with, and what the path's levels are, needs a dump of
  the top design with the current decoder.
- **The geared motors' planetary gears** (4): the sun gear 2.779 mm off
  along the motor's axis in both motors; the input gear, which the import
  keeps one level deeper than the STEP export (its spur gear's own
  component inside it), 18.9 mm, each copy turned otherwise about the
  motor's axis. The planet gears are where the STEP export has them. Cause
  not established.
- **Two connectors of the motor drivers** (2): the stored body itself has
  474 faces (the STEP export's solid 478: it splits some), on planes,
  cones and two tori, with four edges on exact intersection curves; the
  import's body has every face but no volume, so the shell does not close.
  Which face or edge does not build needs the driver board's own import
  traced. *(mitcad#2731: the decoder itself reads the stored body as a sheet,
  before any building: every loop closes, but four edges are used by one
  face only (`mitcad-f3d-inspect bodies -v` lists such free edges now); the
  driver board's import puts it in as a sheet. Whether the four are two
  coincident pairs the file never joined is the next reading.)*
  *(mitcad#2848: neither coincident pairs nor a gap. On each side of the
  connector the free edges are a 3.45 mm line along the top of a 0.1 mm
  fillet and a 0.87 µm line at its end, and they belong to two faces the
  file stores double-sided with material on both sides (containment
  `in`): a strip 0.5 µm wide on the fillet's own cylinder, reversed, and
  a triangle on the neighbouring cylinder of radius 0.2 mm. They hang on six edges of
  the solid, each then used by three faces. Without the four faces every
  edge of the other 470 is used once each way: the shell is closed. The
  decoder reads the containment now and leaves such embedded faces out of
  a shell that closes without them (`Body::drop_embedded_faces`,
  `core/f3d/ASM_FORMAT.md`), so the body is a solid; no sewing and no
  tolerance are involved. Tests: `mitcad-asm`
  (`an_embedded_double_sided_face_is_left_out_of_a_solid`,
  `a_double_sided_face_of_a_sheet_stays`).)*

**Measured after mitcad#2556, and the paths through the copies read to
the end (mitcad#2597).** Recounted from the saved report and bodies of
the bundle-dev-180 check's run (with mitcad#2556): **3508 of the 3534
solids** within 0.1 mm (the 26 left as predicted), 8 items fall back in
all documents (the one-face offset and the gear ring's extrusion are
read), one of the top design's joints is kept as an as-built joint
(Assemble5) and 95 joints of the package come in as joints. The top
design's paths through the wheel assemblies and the geared motors were
read from the file with the decoder's placement-history layout
(`build/placements.rs`): each path's last placement against the STEP
export's placement of the same part.

| group | solids off / solids | the file's paths against the STEP export | the import |
|---|---|---|---|
| the wheel assemblies' side parts | 4 / 4 | exactly the STEP's placement | grounded in their own document: the path's position left out, the part stays where the side assembly puts it (10 mm off, and at the design's origin in the second side assembly, whose own path is only its insert's identity) |
| the sun gears | 2 / 2 | exactly the STEP's placement | grounded in the planetary assembly: left out, 2.779 mm off |
| the wheels' tyre and first bearing, the first side's cage shaft | 6 / 6 | the STEP's placement 6.000 mm up | the wheel's (and side assembly's) own captured positions move them from their stored places; the path was taken as already there, compared with the stored placement: 6.4 to 89 mm off |
| the wheels' hub | 2 / 2 | the STEP's placement 6.000 mm up | grounded in the wheel: left out, 17 to 19 mm off |
| the wheel shafts, second bearings, older wheel systems, second cage shafts | 8 / 8 | the STEP's placement 6.000 mm up | at the path's placement |
| the input gears | 2 / 2 | on the motor axis where the STEP has it | no position: the path through three documents (motor, planetary assembly, gear) is not placed; cause not established without the import's trace |
| the motor drivers' connectors | 2 / 2 | | the body has every face but no volume (above; read as a solid since mitcad#2848: four embedded double-sided faces left out) |

Three readings are fixed (the first tried twice before, mitcad#2597 and
mitcad#2731's first round; the third mitcad#2731):

- **A grounded level inside a copy.** Positions of grounded occurrences
  were left out (MitCad does not move a grounded occurrence), so a part
  grounded in its own document stayed where that document has it,
  wherever the design's paths put it. The position the paths give at the
  end (`INSIDE_PLACEMENTS_INDEX`) now moves a grounded level after the
  timeline: a `move_occurrence` feature in its parent, by the motion from
  where the timeline leaves it (`move_grounded`; a Move that lists a
  grounded occurrence moves it and keeps it grounded, mitcad#1196). Its
  stored transform stays its document's, so every joint of the copies
  and of the design is solved where the documents have it. A captured
  position of the timeline still leaves a grounded occurrence out. Two
  other ways were measured and taken back. Placed before the replay (its
  stored transform, freed and grounded again; the bundle-dev-181 and -183
  checks), the copied documents' own joints on it carried the levels
  joined to it along: in the wheel assembly document's own import the
  wheel's hub took the wheel's two bearings with it by the wheel's own
  as-built joints, and the assembly's Assemble5 and Assemble6 on those
  bearings were kept as as-built joints (93 joints of the package instead
  of 95). Placed before the replay with those copied joints suppressed
  where they no longer held (mitcad#2731's first round, its traced run):
  the wheel's second bearing fell back to the place the wheel's file
  stores for it (103 mm away; the wheel's own joints are what put it on
  the axle), the assembly's Assemble6 on that bearing, kept as an
  as-built joint, moved the whole wheel by 69 mm, and the wheels' parts
  ended 25 to 116 mm off (still 93 joints). Tests: `core.import`
  (`a_grounded_level_inside_a_copy_takes_the_placement_of_the_paths_through_it`,
  `a_copied_joint_on_a_grounded_level_is_solved_before_the_level_moves`,
  `a_copied_joint_holds_where_the_paths_move_the_whole_copy`: paths that
  move a grounded level and the level joined to it together move the
  copy's occurrence instead, `outer_placements`).
- **A level the other document moves from its stored place.** A path
  whose last level is where the other document has it makes no position;
  that was decided against the level's stored transform, while the copy
  carries the other document's own captured positions and joints, which
  move it (the wheel's own positions put its tyre 89 mm and its bearing
  25 mm off the axle). The test now takes where the other document's
  import leaves the level at its end (`end_placement`), where the paths
  put the outer occurrence where the design stores it (an occurrence at
  the top of the design); elsewhere the stored transforms decide, as
  before, as the positions are worked out against the design's
  placements (an older layout keeps no transform on the occurrence's
  node). The outer occurrence's own placement worked out from the paths
  still uses the stored transforms. Tests: `core.import`
  (`a_path_to_a_level_the_other_document_moves_from_its_stored_place_places_it`,
  `a_copy_placed_otherwise_than_its_paths_say_keeps_the_stored_test`).
- **A level the design's own captured position moves inside a copy.**
  The input gears (the first deviation of item 2 of mitcad#2731, read from
  the decoded design streams): the planetary assembly inserts the gear's
  document (a spur gear at the identity in it), and its captured position
  Position3 (item 11) puts the spur gear 13 mm off the motor's axis, at
  (8.58, -9.80, 0.31) mm, the place the import gave it. The path the file
  stores through the gear's occurrence ends at item 7 on the axis, at
  (0, 0, -10.3) mm, where the STEP export has the gear; it was taken as
  already there (the gear's document has the spur gear where the path
  does, the occurrence's own placement worked out from that same path), so
  it made no position after the timeline and the captured position stayed
  the last word; the geared motor and the top design store no path that
  far down, so their copies carried it. A path whose level is where the
  other document has it now still makes the position after the timeline
  where the design's own last captured position of that level (same
  occurrence path from the root, the same levels by their GUIDs) puts it
  elsewhere (`captured_elsewhere`); the trace says "(a captured position
  of the design put it elsewhere)". Test: `core.import`
  (`a_path_to_a_level_the_design_captured_elsewhere_places_it_at_the_end`).

Measured in the bundle-dev-181 and -183 checks and their send-back runs
(both changes): 3510 of 3534 solids placed (24 off), the wheels' tyres
and bearings at the file's placement, 6.000 mm above the STEP export
with the rest of the axle groups; with the grounded levels left again,
26 off are expected (the sun gears 2.779 mm). mitcad#2731's traced run
(grounded levels placed before the replay, copied joints on them left
out): 24 off, the sun gears placed, 93 joints, the wheels' parts 25 to
116 mm off (above). With the grounded levels moved after the timeline, 24
off at most are expected with 95 joints: the sun gears placed, the wheels'
hubs where the wheel assembly's paths put them. The top design's paths to
the wheel side parts are none: they follow their side assemblies, and the
top design's path to the second side assembly ends at the top
occurrence's stored transform (the identity of its insert), which puts it
near the design's origin (Assemble5's 136.6 mm). The trace names each
path through a copy (the occurrence, its document and the inner levels),
whether its level was taken as there, and where each position inside puts
its occurrence, "(grounded)" for a grounded one. The
axle groups' 6.000 mm is the file's own: every stored placement of the
wheel shaft, wheel, older wheel system and cage shafts (the top design's
paths after its joint that places each wheel assembly and after every
later item, the wheel assembly's and the side assembly's own stored
transforms) has the axle at 24.5 mm in world z where the STEP export has
18.5 mm, and no stored step anywhere has 18.5 mm; the export was made in
another state of the adjustable axle than the file stores. The import
follows the file.

**Measured after mitcad#2731 (mitcad#2848).** The package imported in the
import lab (four threads, traced) and counted by the package's script from
that run (`--from-run`, the STEP solids from an earlier run's
`--reference-bodies`). On dev 199398ccd7 (mitcad#2731 in): 3510 of 3534
solids placed, the sun gears and input gears among them, but 18 of the top
design's joints not joints and 80 of the package's (95 expected), and the
front motor part (129.9 mm) and the blade's three parts (2.7 to 11.6 mm)
off. With the three changes below: **3518 of 3534** placed, every joint
of the top design a joint, 98 joints of the package, 4 fallbacks. The 16
solids left are the axle groups of the two wheel assemblies, each exactly
6.000 mm above the STEP export: the file's own placement (above).

- **The paths that end where the occurrence stores itself place it.**
  The first deviation was the first wheel assembly's own placement: the
  paths through it "place it 3 ways". Five paths go into the wheel (its
  rim, tyre, bearings, older wheel system) and go on after the joint that
  places the wheel assembly (item 9), with steps at items 10 to 63 that
  only turn the wheel on its axle (the design's later joints). Taken off
  as the wheel's stored placement in the other document, those steps
  turned the whole wheel assembly about the axle: it came in at
  (93.0, 24.29, 29.44) mm where the file's own steps for the occurrence
  (7, 8, 9) end at (93.0, 8.55, 8.0) mm, 16.5 mm from the axle either
  way, turned. The two paths to the wheel shaft and the second side
  assembly's cage shaft end at item 9, exactly where the occurrence's own
  placements do, and were outvoted. Before Position4 the wheel assembly
  stood where step 8 put it, Assemble5 was kept as an as-built joint
  there, and each later joint of the top design moved the wheel assembly
  105.8 mm back to it, so 16 were left out (and Assemble8 kept as an
  as-built joint); the front motor part and the blade followed joints
  left out. Where the paths part ways, the group that leaves the
  occurrence at its own last stored placement now wins over a larger one
  (`outer_placements`; the trace says "the paths of group N end where
  its own placements do"). Test: `core.import`
  (`the_paths_that_end_where_the_occurrence_stores_itself_place_it`).
- **A path that ends at the occurrence's own stored transform.** The top
  design's path to the second side assembly of each wheel assembly ends at
  the copy's stored transform, the identity (and a 70 mm move along z in
  the second copy), while the side assembly is not at the identity in the
  wheel assembly's document and the design places the copy elsewhere: the
  insert's transform kept as the path's placement, not a placement of the
  level. Taken as one, it put the side assembly at the design's origin and
  Assemble5's side one 136.6 mm from side two. Such a path now makes no
  position and is not counted among the paths that place the outer
  occurrence (`insert_transform_only`); the trace says "(the path ends at
  the occurrence's own stored transform)". The side assembly stays where
  the wheel assembly's document has it, which is where the STEP export
  has it (its side part at x = 45.948 mm in both), and Assemble5's two
  sides meet exactly at (46.0, 8.55, 8.0) mm. Test: `core.import`
  (`a_path_ending_at_the_occurrences_stored_transform_does_not_place_its_level`).
- **The connectors' body** reads as a solid (the four embedded faces left
  out, above), and both connectors are placed.

**The single-document corpora with these rules (mitcad#3023).** Measured
in the import lab on dev 47fe710849 against the same tree with the three
rules taken out (the containment read and the two path rules reverted),
so that only they differ; the debug build, `--time-limit 600 --hang-limit
600`, every file once in each state:

| corpus | files | same report | differ | no report in a state |
|---|---|---|---|---|
| `.f3d` (`MITCAD_F3D_CORPUS`, `MITCAD_F3D_MODELS`, `MITCAD_F3D_BACKUP`) | 1053 | 1050 | 1 | 2 |
| `.ipt` (`MITCAD_IPT_CORPUS`) | 16 | 16 | 0 | 0 |
| `.dwg` (`MITCAD_DWG_CORPUS`) | 34 | 34 | 0 | 0 |

"Same report" compares every item's outcome, every final body against the
file's (present, faces, volume, box and centre within 0.01 mm), the
history states matched, the joints and the components; beyond the reports,
the traced bodies of every history state (volume, area, faces, centre) are
the same in both states of every file with a report in both. An `.ipt`'s
note differs only in a time (30.0 s against 30.6 s). The path rules apply
in one design (a group of paths ending where its occurrence stores itself
is taken), and its report is the same as without them; the embedded-face
rule changes none of the stored bodies the imports compare.

- The one difference is a fillet of a backup design that comes in
  parametric or falls back from run to run in both states (the baseline fell
  back in two of three runs, the rules' state in three of three): its
  edges, found against the next history state, give the state only within
  0.1 mm at corner faces, so it looks on for a closer definition; when the
  first round of its definitions ends with more of the item's 60 s left than
  the slow definition ran (20 s, cut at its share), that one is tried again,
  runs to the end of the item's time, and the close definition, built again
  after it, is cut at once ("the item's time was over"). Not the rules: the
  replay's second round (`Turns`, `core/import-replay`), timing only. (Since
  mitcad#3765 the close definition is built again within a time of its own,
  `loose_retake_seconds`.)
- The two designs without a report run out of the lab's 8 GB per import in
  both states (one of them came in once with the rules, in 44 s).

### Ground and unground items (mitcad#2706)

Eight as-built joints of the two planetary gear sets (in the copies of the
planetary assembly in the top design, four per set: a planet gear, the two
rings and a second-stage planet gear against the output carrier and the
sun gear) failed on recompute: neither side could move, both were
grounded, and the joint did not hold where they sat. What the file and the
import did with both ends of each:

| | the file | the import before |
|---|---|---|
| grounding | the planetary assembly's 43 ground items take each of its 15 occurrences in turn: grounded, freed, grounded, freed …; at the end only the first one inserted stays grounded, none of the joints' ends | every ground item grounded its occurrence: all 15 grounded, both ends of each joint |
| the ends' placements | the top design's paths through the copies place the gears, rings and sun gears (where its STEP export has them) | the grounded levels' positions left out (MitCad does not move a grounded occurrence): the sun gears stayed where the planetary assembly's own file has them (2.779 mm off), the planet gears' inner levels went where the paths put them; the joint's relation, from the planetary assembly's own import, no longer held between them |

A ground item's byte after its root part (before its placement
reference) is 1 where it grounds the occurrence and 0 where it frees it
again (an unground item): in the planetary assembly every occurrence's
items alternate 1, 0, 1, 0 …, never the same twice in a row, and the top
design grounds its shell and frees it again at once; every ground item of
the reference models and the corpus has 1. The decoder reads the byte as
the item's `isGrounded` and grounds in the occurrence tree only the
occurrences whose last ground item grounds them; the replay frees an
occurrence at an unground item (`frees … again`, counted as
`ungrounded`). So the gears, rings and sun gears are free, their joints'
sides can move, and the positions the top design's paths give them inside
the copies are no longer left out; the top design's shell is not grounded
either (it is still placed along the paths inside it, as before). Tests:
`f3d-design` (`unground_items_free_their_occurrence_again`) and
`core.import` (`unground_items_free_their_occurrences_again`); the
package's recompute errors of joints whose two sides cannot move are
counted by `cli.f3d_reported_package` (`STILL_JOINTS_AT_MOST`, 0).

## Derived designs (mitcad#324)

A derive item (`DerivedContext`) brings bodies of other documents into
its component: a part drawn in the context of an assembly derives the
bodies of the assembly's other parts it is built around. The decoder
reads its record (`build/derive.rs`, SCHEMA.md §5.3 `DerivedContext`):

- **The source design**: a reference to the root component of the
  document the derive was made in (an assembly), through that document's
  key, and its name twice.
- **The entities**: per entity its own base feature in this design (the
  bodies it holds), the entity in the document that holds it (a part the
  source design places; a body object, by its id there and the document's
  key), the properties that stay linked (`Appearance`, `Geometry`,
  `PhysicalMaterial`, `Properties`, `Transform`) and a placement.
- **The placements**: the deriving design's in the source design, and the
  entity's occurrence's there, each an occurrence path of the source design
  (GUIDs from its root down) with a matrix where one was captured. Where
  there is none (the deriving design's placement in 8 of the 9 body
  derives of the corpora), the path is
  looked up in the source design's own occurrence tree: the source
  design's file is found like the documents the design refers to and its
  design streams are decoded for the tree, not imported
  (`derive_sources.rs`). Where a matrix is stored it is the full
  placement down to the entity's component *(the one design that has
  them: its derived body is where the matrices put it)*.

The derived body is where the derive puts it in the deriving design,
`placement(design)⁻¹ · placement(entity)` *(the stored derived bodies of
the corpora)*. The import (`derive.rs`) treats each entity's document as a
document the design refers to (*Components of other documents* above):
found, imported from its own file and copied into the design, here as a
hidden occurrence in the item's component at that placement (the levels
the body's component sits at inside the copy taken off). The item becomes
MitCad's `derive` feature (`reference/sketch-projections.md`, *derive*): a linked copy of the
copy's body that its own import matched to the body object (its
`_f3d.appearance` body records, `DesignReport::body_entities`), checked
against the file's history like any other item. A derive whose record
lists no entities brings nothing: skipped as no geometry. The hidden
sources' bodies lie under the derived copies, so sketches' faces and linked
curves are not looked for on them.

**Corpora** (each design once by its content, imported alone with its
reference folders; 14 designs, the main corpus' package design among
them):

| | achieved / target |
|---|---|
| derive records decoded | 23 / 23 (9 bring bodies, 14 nothing) |
| derives that bring nothing: no geometry | 14 / 14 |
| derives of bodies parametric, checked against the history | 7 / 9 |
| their bodies matching the file's state after the item | 10 / 12 |
| final bodies of these designs exact (\|dV\| < 1e-6) / within 0.1 % / off | 21 / 4 / 0 of 25 (as without the translation) |
| sketches on a derived body's face (were on fixed planes) | 4 / 6 |
| linked curves of the sketches after them as projections (were kept fixed) | 144 / 229 |

The two derives that stayed fallbacks then: one design's derived body is
not the referenced version's final body (3.0 % more volume, its centre
4.9 mm away; mitcad#4185 below); the other's source version
is not in the reference folders (another version of the document stands
in, a different body; since mitcad#4035 such a derive, whose result is
not the file's, is a base feature of the bodies the file stores for it,
parametric and read: the version it derived is not at hand). Their sketches stay on fixed planes with their 77
linked curves fixed, as before. The other 8 linked curves still fixed are
in a design that derives the same body twice to the same place: each
follows two coincident edges.

**A derive made in a version of its source design that is not at hand
(mitcad#4185).** The first of those two derives is in no state of the
part's file at all: it has the 59 faces of the part's state after its
tenth item, but the part 10 mm longer (2.6 % more volume, 1532 mm² more
area, its centre 5 mm along the length), so the derive is of another
version of the part. The derive was made in version 3 of the assembly
(its source design's URN; the design's `Manifest.dat` names version 4),
and the reference folder it is kept in holds version 6 of that assembly,
which places the part's version the folder has; the version the derive
took its body from is not at hand. The
reference lookup finds the assembly (the derive's source design, read for
its placements) only at another version than the one the derive names
(`Found::note`); it marks such a derive's source in the dump
(`_f3d.found_other_version`, `mark_sources_of_other_versions` in
`core/import-replay/src/derive.rs`, called from
`core/ffi-imports/src/f3d_import.rs`). A marked derive whose derive of the bodies
at hand is not the file's state comes in as a base feature of the bodies
the file stores for it (parametric, read), as a derive whose documents are
not found or are found only at another version does
(`source_of_other_version`): those bodies are what it brought. A marked
derive whose result is the file's state stays MitCad's `derive`. The items
after it (sketches on the derived body's faces, extrusions, a modelled
thread, fillets and a chamfer) are drawn on those bodies as the file's are.

**Tests.** `core.f3d`: a synthetic derive record (source, placements,
one body, the linked properties) and one that lists nothing; the
placement of an occurrence path in a source tree. `core.import`: a part
deriving the block of another document from an assembly (the hidden
filled component, its placement, the derive's link and copy), a derive
that brings nothing, and one whose document is not found
(`fallback_tests.rs`: with the file's history, such a derive is the base
feature of its stored bodies, mitcad#4016; so is one whose document is
found only at another version than the design used and whose result is
not the file's, mitcad#4035, while at the version used it stays a
fallback).
`core.model` (`link_tests.rs`): the derive feature, its link, following
the source, the design file, and Paste New of a component holding its
hidden source.

**Derives made in the design around a document (mitcad#2966).** A part
drawn in an assembly's context derives the assembly's other parts, and
the assembly then places the part. Imported for that assembly, the
part's derived copies lay a second body over each part the assembly
places itself: in a reported package the shield document's two derived
side plates lay on the shell's side plates and the blade assembly's
derived base on the shell's base, the coincident faces of two shown
bodies drawn in stripes (the hatching in the side plates' slots). The
package's own export keeps each of those documents' own bodies only
(the shield one solid where the import showed three, the blade assembly
one where it showed two). So the import of a document the design refers
to finds each derive's source design as it finds references
(`f3d_references::context_derives`); a derive made in a design on the
import's stack (one being imported around the document, not the document
itself) is named to the import (`Options::context_derives`), which hides
its bodies after the replay (`Importer::hide_context_derives`, in the
import's undo step; the report's `components.context_bodies_hidden`).
The copies of the document take the bodies hidden; the document opened
on its own, or placed in another design, shows them as before. Test:
`core.import` (`a_derive_made_in_the_design_around_it_is_hidden`).

## Sketches on other components' faces, linked curves as projections (mitcad#225)

A sketch may lie on a face of a body of another component (a sketch of
the root on a circuit board's face), and its linked curves (projected
edges and faces, *Sketch curve flags* below) follow edges of its own
component or of others. The model keeps both through occurrence links
(mitcad#100, `reference/sketch-projections.md`, *Geometry of other components*); the import
uses them (`linked.rs`):

- **The plane.** A sketch whose component the decoder gives, and that no
  planar face of its own component carries, lies on the planar face of
  another component's body, seen through one of its occurrences (those of
  components of other documents, mitcad#196, included), that is in the
  sketch's plane: the only one looking along the sketch's normal, else
  the only one against it. It comes in on that face with a `plane_link`
  (the occurrence path from the root to the face's component, and the one
  the sketch's component is seen at: its first path) instead of a fixed
  plane; the note names the component and occurrence. Of several such
  faces, those through the point of the file's record of the face the
  sketch is drawn on are taken where any is, within the import's
  geometric tolerance (mitcad#4081: a knob's top split in two by a
  groove, a sketch on the inner half whose points lie on both). The
  `.f3d` streams name that face by its recipe (`face_input` in
  `core/f3d-design/src/build.rs`; before, a face without names), and the
  history finds it at the sketch's point of the timeline in every
  component's history, as a construction plane's face
  (`core/f3d-design/src/inputs.rs`): its point, inside the face, is in
  the coordinates of the face's body; an external dump's point is moved
  as the sketch's frame is. The same point orders the planar faces of the
  sketch's own component. Before the point, the file's record of the face
  says where it is (`FaceOwner`, `by_owner`, mitcad#4318): the faces of
  the occurrence placed where the face was selected (`_f3d.context`, in
  the coordinates of the item's component in the file, the root's for a
  sketch the file gives the root as owner, taken into the design's) are
  kept where any is, then of those the faces of the component whose
  history holds the face's names (`_f3d.component`) where any is; the
  placement first, as the decoder takes the first of two histories that
  name a face alike. (Both after the occurrences the reference's object
  is found in, `in_occurrences`, mitcad#4313, which tells copies of one
  component apart; this tells components placed apart.) GitHub #1473's
  metal case: a sketch of the root on
  the back faces of two components' sheets, both placed apart from the
  component the cut is in and in one plane under all of its points, whose
  record point lies on both faces in their own coordinates, came in on a
  fixed plane; the record now picks the face, linked through its
  occurrence. Two faces left (two parts' faces at one height) leave the
  fixed plane. A sketch drawn on a profile of another sketch (a
  `referencePlane` of kind `profile`) takes that sketch's `plane` and
  `plane_link` where both are sketches of one component in one plane
  facing one way: MitCad has no plane of a profile of its own, and a
  profile lies in its sketch's plane, so the two move together. The faces are
  each placed body's (`planes::body_planar_faces`), not the replay's body
  view, which leaves the copies of other documents out while the design is
  replayed: before mitcad#3120 a sketch on a face of an inserted part came
  in on a fixed plane although its projections found the part's edges.
- **Projections.** The file does not name what a linked curve follows,
  so the replay is searched: the edges of the sketch's own component and
  those of every other component's bodies through each of their
  occurrences (bodies whose box does not come near the sketch left out),
  moved into the sketch's component. A linked line, circle, arc or
  ellipse that exactly one edge projects onto (within the snap's 2e-3 mm,
  else within the import's geometric tolerance, mitcad#2921;
  the edges in the sketch's plane first, as the file projects the face a
  sketch lies on) becomes a linked projection of that edge: with a `link`
  when the edge is another component's, without in its own. The edge's
  name must give one curve, and the curve must already be where the
  model's projection puts it (the snap put it there: the choice of edge is
  made once, and the snap puts the curve on the chosen edge's projection
  first, mitcad#227; a line the edge runs the other way round is turned),
  so following it moves nothing on import. The sketch is tried with the
  projections first, then, at each level, without them. A linked line or
  spline left follows an edge of any kind, or a chain of edges end to end
  (mitcad#389), with the same preference: where several edges start a
  piece of it, the edges in the sketch's plane, then of coincident copies
  in place the copy in the body the sketch lies on (mitcad#2712).
- **Curves of earlier sketches** (mitcad#3767, mitcad#3768). A linked
  curve no edge takes that lies where one curve of an earlier sketch of its
  component projects becomes MitCad's projection of that sketch's curve
  ([*Signed horizontal and vertical distances; linked curves on an earlier
  sketch's curves*](f3d.md#signed-horizontal-and-vertical-distances-linked-curves-on-an-earlier-sketchs-curves-mitcad3767)):
  also a shaft's outline drawn in the first sketch and projected into the
  second before any body exists, which then follows the shaft's size, and
  a revolution's profile linked to the radius line of the sketch its wings
  are drawn in, which follows the radius when a parameter changes it
  (mitcad#3765).
- **Sections of earlier sketches' curves at lone points** (mitcad#3765). A
  lone point of the sketch (no curve of it names it, not fixed, not
  reference geometry) that lies within 1e-6 mm of where one line, circle
  or arc of an earlier sketch of the same component crosses the sketch's
  plane becomes a linked section of that curve (`sketch.project` with
  `"section": true`, mitcad#998), its points following the fresh
  crossings. The file keeps no link on points, so this is inferred from
  where they lie, and the note says so ("n points where curves of earlier
  sketches cross its plane as their linked sections (inferred from where
  they lie)"): a curve that crosses the plane is taken before a line lying
  in it, and a point where several of either cross stays as it is (the
  revolution's profile ends its outer line on the wings' tip arc's
  crossing and its bore's line on the hole circle's, so the cap follows
  the wings' radius and the hole). The earlier sketches' curves are
  gathered only for a sketch that has such points.
- **Kept fixed.** A linked curve no edge or several edges project onto
  (a wall's top and bottom edges seen along it), a spline, or one whose
  point the snap could not move (shared with a curve put elsewhere) stays
  fixed reference geometry, and the sketch's note says so: "n linked
  curves as projections (k of other components); m linked curves kept as
  fixed reference geometry (no single edge of the replay they follow)".
  A copy of a sketch in another component (*Components*) keeps its linked
  curves fixed.
- **Fixed copies of linked curves** (mitcad#3771). A curve the file keeps
  fixed but not linked that lies exactly where a linked curve made a
  projection lies, on the projection of the same one edge, follows that
  edge too: it is the file's copy of an earlier projection whose link was
  lost (a sketch placed on its face anew projects the face's outline
  again; the earlier projections stay as fixed curves, and what was drawn
  on them still hangs on them). The note counts them apart: "n fixed
  curves lying on linked curves follow the same edges (copies of earlier
  projections whose link the file lost)". A fixed curve with no such
  linked twin, or on edges of several, stays fixed (`linked::lost_links`).

A linked circle keeps where the file starts it (its `start_angle`, the
seam of what is made from it) when it follows its edge (`reference/README.md`).
A sketch with such links stays in its own component (the bodies its
links name are not its component's).

Six assembly designs imported one at a time (with their reference
folders): sketches that stood on a fixed plane because their face was not
found, now on a face of another component; linked curves now projections
(of other components / of their own component) and those kept fixed. The
item outcomes and modelling inputs are the same as before in all six.

| Design | Sketches on another component's face | Linked curves as projections | Other / own component | Kept fixed |
| --- | ---: | ---: | ---: | ---: |
| `e3c34193` (a circuit board with a part around it) | 1 / 1 | 525 / 537 | 499 / 26 | 12 |
| `c3e08097` | 5 / 10 | 192 / 266 | 58 / 134 | 74 |
| `48ff426e` | 9 / 9 | 428 / 470 | 126 / 302 | 42 |
| `52ba7a15` | 5 / 8 | 400 / 450 | 192 / 208 | 50 |
| `bd57969c` | 4 / 9 | 191 / 265 | 57 / 134 | 74 |
| `db73863f` | 2 / 4 | 92 / 193 | 32 / 60 | 101 |
| all | 26 / 41 | 1828 / 2181 | 964 / 864 | 353 |

The sketches left on fixed planes have no planar face of any replayed body
in their plane at their point of the timeline (in the two related
designs `c3e08097` and `bd57969c` the replay has no bodies of other
components there yet). The linked curves left fixed have
several edges projecting onto them (a wall's top and bottom edges seen
along it), none (splines, edges of bodies not replayed), or a point the
snap put elsewhere.

## A revolution's touching regions, and a snap that keeps the sketch's regions (mitcad#227)

The example design's Revolve3 (a 360° cut of two thin regions that share
an edge: the wedge between a wall of a cylinder and a cone and the line
across both) fell back with 1077 mm³ cut where the file cuts 1050 mm³. The
ticket named the snap of linked curves (a line put on an edge 2 µm away,
splitting the profile); on main after mitcad#224/#225 that no longer
held: the solved sketch is the file's numbers to 1e-15 mm (the snap moved
nothing), its two regions are the file's two profile regions exactly
(1.454 and 4.846 mm²), and the cut failed on the file's own stored body
too. The cause was the revolution: each region revolved on its own gives
the file's volume (245.655 + 804.642 = 1050.297 mm³), but the two solids
fused and simplified (`BRepAlgoAPI_Fuse::SimplifyResult`) merged the two
parts of the cone face (the line the shared edge cut in two) into one
face built wrong (the fused solid alone was 1077.658 mm³, its centre of
mass off the axis). Regions that touch are now united as one planar face
before the turn (`geometry/src/revolve.cpp`; the straddling profiles did
so already), so no shared face is left for the fuse to merge; geometry
test `test_touching_regions`.

The snap (`snap.rs`) now follows the ticket's rules:

- **One decision per curve.** The projection rule's choice of edge
  (`linked::choices`: the distinct edges whose projection the curve lies
  on, those in the sketch's plane first, the curve follows the only one)
  is made once; the snap puts the curve on that edge's projection first,
  then on any other fitting edge whose projection keeps the points
  already placed (two edges' projections may differ by nanometres), and
  the projection follows the same edge.
- **The regions stay the file's.** A curve is moved only when the curves
  it meets, and how (a crossing inside both, an end of one on the other),
  stay those of the file's numbers, for the curve and for every curve the
  move touches: points the file holds coincident move along, points held
  on the curve go with it (the solver takes them), corners two curves
  share are the solver's and not counted. A curve whose contacts would
  change stays where the file stored it; the note says "n left where the
  file stored them: a snap onto the model's edge would change the
  sketch's regions" and the trace names the contacts. (Checking every
  curve a point of which had moved in any earlier snap, instead of the
  curves this move touches, cost 0.5 s on a 166-curve sketch; scoped, it
  costs nothing measurable.)

The example design (150 items, 78 of them occurrences and one a component
insert that place components without geometry of their own):

| Group | Target | Achieved |
| --- | --- | --- |
| Occurrences | placed as in the file | 78 / 78 (the final bodies the file's, volumes within 0.002 %) |
| Modelling items (71) | parametric | 68 / 71 (before 67 / 71) |
| their inputs | read from the bytes | 54 / 54 (0 inferred, 0 unknown; before 53) |
| Sketches (14) | imported, on the right plane | 14 / 14 |
| linked curves as projections | | 525 / 537 (12 kept fixed: several edges project onto them) |
| Suppressed in the file (4) | definition imported as suppressed | 2 / 4 |

Left, each with its cause:

- **Fillet9** (fallback, also on the file's own stored state): a 0.9 mm
  rounding of the 135° edge between Chamfer3 (0.5 mm) and a cylindrical
  band beside it only 0.300 mm high (its seam; C-Pattern2's slots cut it).
  The rounding needs 0.373 mm of the band (r·tan 22.5°), so the ball must
  run over the band's far edge onto the blend face beyond; OCCT's rolling
  ball with the port's overflow patches fails ("the radius may be too
  large"); 0.7 mm builds. The overflow class of mitcad#121 (a narrow band
  bounded by a blend face and cut by pattern slots), not this ticket.
- **Extrude4, Extrude5** (suppressed in the file, placeholders): the
  decoder gives Extrude4's two-sided extent only as guesses (its extent
  records are not decoded), and a suppressed item has no history state to
  check guesses against; Extrude5 cuts the body Extrude4 would make.
  Decoding the two-sided extent records would bring both in.

The 37 designs whose earlier reports had an extrusion or revolution not
parametric (the designs the snap could touch), imported with main's
import and with this one, item outcomes and the sketches' notes compared:

| Group | Target | Achieved |
| --- | --- | --- |
| Sketches whose regions are the file's | all | no sketch's outcome or regions changed (502 sketches; 0 curves left where the file stored them) |
| Curves snapped onto the model's edges | as before or more | 2162 / 2159 before (one design 42 / 49: edges the projection rule prefers place a shared point elsewhere, its projections 150 / 149) |
| Linked curves as projections | as before or more | 3858 / 3857 |
| Items parametric | as before or more | 1575 / 1574 (Revolve3 of the example design's other copy; nothing lost) |

## Parts of items, face profiles and sketch heights

Three readings of mitcad#169 (a design whose base body is moved into a
component of its own after a lid's first body was extruded from a sketch
on it):

- **Parts of items in other components.** A feature that changes the
  bodies of several components (screw holes cut through a lid and the
  base under it) is one timeline item, owned by one component, and one
  feature more of the item's class in the feature list of each other
  component it changes, with its own inputs (the same profile, that
  component's bodies), its own item tail and its own operation in that
  component's history, which no timeline item names. The design's table
  of item parts (class `12D00AC0`, `classes::ITEM_PARTS`) lists each such
  item with its features. The decoder gives every part with a result as
  an item of its own right after its item, numbered after the timeline's
  items, named after the item, with `_f3d.part_of` (the item's index) and
  its own `component` and `result_no`; the import replays it in its
  component like any item, at its item's point of the timeline
  (`Captures::timeline_at`: placements, stops). The item itself, when its
  own component's bodies did not change (result number -1), is skipped
  with a note naming its parts. Before, the parts' operations were states
  no item names, which a base feature brought the replay through before
  the next item of that component. Corpora: every off-timeline extrusion
  with a result of its own is such a part (`mitcad-f3d-inspect
  off-timeline`): `MITCAD_F3D_CORPUS` 5 extrusions in 2 designs, the
  backup corpus 69 in 11 designs, of which 12 (7 designs) are parts of
  extrusions and given as items, and 57 (4 printed-circuit designs) parts
  of a PCB item, which has no translation; besides, a fillet, a chamfer
  and a revolution are given as parts too, and the threads of holes
  (parts of another class) are not.
- **Faces in an extrusion's profile.** The profile slot (role 65) can
  select planar faces of bodies besides or instead of sketch profiles; the
  decoder gives each as a face reference among the extrusion's
  `profile`s (it takes one of the selected profile entries), found in the
  history by its names like the face of an extent. Faces together with
  sketch profiles are projected into the extrusion's sketch (linked; a
  face of another component through the occurrence placing it once,
  which needs the face found in that component's history, mitcad#161),
  and the sketch's regions on them join the selected regions; only into a
  sketch no other feature uses yet, since the projections split its
  regions. Faces alone go into one sketch on the first face, before the
  faces guessed by their areas. Corpora: `MITCAD_F3D_CORPUS` 28
  extrusions of faces only and 3 with sketch profiles too, the backup
  corpus 87 and 10. A face is looked for on the bodies the extrusion joins
  or cuts (its decoded participants) first, then on all: where another
  body has a face through the same point (a body lying against the
  extrusion's own), the bodies' order chose either, and half of a cut's
  ten profile faces went to the other body (mitcad#325: two cuts of one
  design and its copies).
- **A part's profile faces that its item took away** (mitcad#1347). The
  file makes a feature's tool once, before any of its operations; the
  replay makes the item's own operation first, and a cut from a face of
  the item's own body (an extrusion of that face into the body) takes the
  face away before the part in another component is replayed. Where a
  part's profile faces are not on the replay's bodies, the part takes
  them where its item's operation stands
  (`Importer::part_face_sketch`): with the timeline marker before the
  item's last feature, the faces are found as the profile names them, a
  sketch on the first one with their boundaries projected (linked; the
  plane and the projections through the occurrence placing the face's
  component, once) is made there and stays as one of the part's
  features, and the part's extrusions of its regions come after the
  item's operation as before. The faces are read where each is the only
  face that fits there. In one design of the backup corpus a cut of
  another component goes on 0.0043 mm into a plate (its part): the part
  was skipped as within the geometric tolerance, and the plate lacked a
  step whose edge ends a later rounding's tangent chain; with the part
  parametric that rounding's edges are read and the rounding of the
  step's edges after it builds on the replay's body.
- **Sketches lying off their frame.** A sketch on a face can keep its
  points at the face's height in its own coordinates while its stored
  frame lies in a parallel plane through the origin (in the design
  above, 1.6 mm below the base's top face, so the lid's first body came
  out 1.6 mm too low). Where more than half of a sketch's points share
  one height off the frame, the frame moves there (`plane_height`). Four
  files of the corpora have such a sketch, all the same design's.

Coverage, the 56 files of both corpora these touch, before and after
(`--time-limit 300`; one large design left out): parametric 2734 → 2777,
fallbacks 647 → 626, history matches 1642 → 1685, base features that
bring the bodies to a state 89 → 81, no item that came in parametric
before falls back. One part falls back where its operation was a state
no item named before ("does not cut into any participant body"). The
design above: its two parts parametric and the base feature before the
base's second fillet gone; the lid's first body still falls back until
the face its profile selects, on the root's body, is found in another
component's history (mitcad#161); with that lookup it comes in
parametric (no fallback left, 66 items parametric, 38 history matches).

## Joins that merge bodies, tapers that close, symmetric sketch patterns

Fixes from re-importing designs the last census left non-parametric. Over
the 37 re-imports of the designs these touch: parametric items 1522 →
1713, fallbacks 304 → 121, partial items 13 → 5; 25 imports improved and
none got worse (the final bodies of all still agree with the file's).

- **Bodies a join merged stay in the history.** A join that merges bodies
  into another (an extrusion, revolution or sweep joining several
  participant bodies) leaves the merged bodies in the ASM history's state
  as they were, as a combine's consumed tools do (above): the same stored
  body id, the same solid, though the design no longer has them (the API
  reference dumps of such designs list one body less after the join). The
  candidate's result is matched against the state without such bodies too:
  those of the state before it that are unchanged and that no body of the
  candidate's result is (`history::without_merged`). A match retires them
  from that state on (`Oracle::retire`), so that the later items and the
  final comparison do not expect them; the merged volume must be in the
  result body, so a candidate that did not merge them does not match this
  way. Before, such an item fell back to the stored bodies, and the items
  after it that built on them often with it: one design 112 → 173
  parametric items (77 → 16 fallbacks), another 92 → 127, a third 104 → 106.
- **A face profile keeps its taper.** An extrusion of a body's faces
  (*Parts of items, face profiles and sketch heights* above) gave the
  sketch of the face's projected boundary an extent without the file's
  taper; the decoded faces' candidate now takes the taper too (the
  candidates found by the faces' areas are for untapered prisms, and stay
  so). Its provenance is `read` where the stream's extent kinds say the
  distance goes along the sketch's normal.
- **Tapers that close the profile** (geometry kernel, `tapered`): the
  stored designs end a tapered extrusion where its sides meet when that is
  before the end of its distance, instead of failing: a hexagonal socket
  becomes a pyramid, a round pocket a cone, and the volume agrees with the
  API reference dumps (the pyramid's `A h / 3`). The sides of a
  convex profile of lines are intersected as half-spaces (a pyramid, or a
  roof with a ridge for a rectangle), a circle closes into a cone; the far
  cap is gone. OCCT's draft fails on the first and loops on the second. 13
  imports of 3 models (one keeps a thread that falls back for another cause)
  went from a fallback to a parametric extrusion; a profile with holes or
  arcs among its lines that a taper closes stays an error.
- **Three points on a line.** A collinear constraint whose entities are
  three points (a centre line's ends and the origin it passes) is a
  coincidence of the third point with the sketch's line through the other
  two. The API reference dumps cannot read such a constraint (an
  assertion on the geometry count), six have it, all the same sketch
  shape; 4 imports' sketches came in whole.
- **Symmetric rectangular patterns.** The stream's rectangular pattern
  flags are (distance kind, symmetric in direction one, symmetric in
  direction two): all 41 patterns of the API reference dumps agree with
  `distanceType`, `isSymmetricInDirectionOne` and `…Two` (two are symmetric
  in direction one, with 5 and 11 instances; none is in direction two). A
  symmetric direction has the originals as its middle instance, so the
  copies lie on both sides: `patterns[].symmetric` in the sketch (model,
  [reference/sketch-geometry.md](../../model-api/src/reference/sketch-geometry.md), *sketch*), the copies'
  indices counting from the end against the direction. An even count
  stays an error. 3 imports' sketches came in whole.
- **An offset without curves** (the stored list of its offset curves is
  empty: the curves were deleted) binds nothing and no longer makes its
  sketch partial (1 import).

## Joints

`joints.rs` translates what the decoder reads of joints, as-built joints,
joint origins, rigid groups and ground items (mitcad#55, mitcad#81,
SCHEMA.md §5.3) into MitCad's joint features (`reference/assemblies.md`, *Joints*),
and `captures.rs` the captured positions (mitcad#75). Their occurrence
paths (object ids from the joint's component down) become paths of the
occurrences the tree made, those of components of other documents
included (fasteners, inserted parts: empty components, *Components*); a
joint of a level inside a component of another document is left out with
that reason.

**Where the file places the occurrences.** The transform the file stores
for an occurrence is where the item that made it put it; joints, captured
positions and rigid groups after it move it without changing it. The
decoder reads each occurrence's placements after every item that placed
it (`_f3d.placements`, mitcad#81): the occurrences start at their last
ones (else at their last captured positions, else at their stored
transforms), and after each joint item every occurrence must be where it
was before the item, where the file places it after the item, or where it
ends (1e-6 of the size, 1e-7 in rotation), else the definition is taken
back and the next one tried.

- **Joints.** Side one is origin `a` (it moves onto side two, as `a` does
  onto `b`), side two `b`. The file's relation is MitCad's `frame_a =
  frame_b · motion(values) · Rz(angle) · Tz(offset) · flip` with the
  angle and z offset parameters as they are, `flip` the file's flip (its
  `opposed` byte: the frames' z axes opposed), and the x and y offsets
  moving `b`'s origin within its plane (numbers). The joint test model
  (the reference model `joint_kinds` under `MITCAD_F3D_MODELS`: every kind at known values, flipped and
  not, mitcad#81) settles the senses: MitCad's values are the file's
  (turns, slides along x, y or z by the motion's slot, a cylindrical
  joint's turn and slide, a pin-slot's turn and slide along x, a planar
  joint's x and y slides and turn); a ball joint's file values are
  `Rz(pitch) · Rx(yaw) · Rz(roll)`, MitCad's `Rz · Ry · Rx`, so its
  values differ while the placements agree.
- **Checked before it is added** (mitcad#87). The values the motions have
  where the file places the occurrences (at the marker, else right after
  the item) come from the relation (`mitcad_model::joints::motion_values`)
  with the sides' frames; where it does not hold there, no definition is
  added (the note says how far side one is from side two) and the joint is
  kept as an as-built joint at once. Where it holds, one definition is
  added: with the file's limits (rotation limits bound `rz`, slide limits
  the slide; planar and ball limits are left out, which motion they bound
  is not decoded) when they hold the values, with the values as the
  joint's `position` where the rest value is another; else without the
  limits (`its limits left out (outside them: rz is … there)`). A joint
  item takes one recompute instead of one per definition tried and its
  undo.
- **Offsets the file stores rounded** (the owner's decision in mitcad#81):
  where the relation holds but for the offset along the joint's z, by at
  most half a unit of the last digit of the offset parameter's expression
  (`-2.646 mm`: 0.0005 mm; expressions with decimals only), the parameter
  keeps its name and takes the offset the placements give (`its offset …
  from the placements`). The joints of the corpus that seemed rounded
  hold with the stored offset at the placements after them (the stored
  transforms are older): none needs it.
- **Sides.** The frames are the file's stored ones, in the components the
  paths end in. A side goes on geometry of that component at the joint's
  point of the timeline that gives the frame, with a `frame_override` for
  the parts it does not give (a planar face's origin is its middle, so a
  key point elsewhere on it is an override): a joint origin the side
  names, construction geometry its key point or direction names (the
  component's origin point, planes and axes, imported construction
  features), circular edges centred on the frame's origin along its z
  axis, planar faces through it across z, faces of revolution about z
  (edges first when the key point is on an edge; at most eight). The
  faces and edges come from one pass over each body
  (`Kernel::face_geometries`, `edge_geometries`, mitcad#87) instead of
  finding each by its name. Each is checked by resolving it as the joint
  will (`joint_frame`). Else the side is a fixed plane with the frame, and
  the joint is `partial`. A side on a component of another document (a
  fastener's joint origin) goes on the origin of the empty component
  standing for it, with a `frame_override` where the file's frame there is
  not the identity.
- **Kept as as-built joints.** A joint that does not hold becomes an
  as-built joint of its kind at the placements at its point of the
  timeline (`relative` from them; the motion frame side two's), else a
  rigid one, with a warning and the reason; the item is `partial`. A
  joint whose motion is not decoded is left out.
- **As-built joints.** `relative` from the placements at its point of the
  timeline. The file records the joint's frame in each occurrence's
  component; where those frames disagree with the placements a warning
  says so (the placements are kept). Kinds with motions take the recorded
  frame as their motion frame, on geometry of occurrence two's component
  as for a joint's sides, else of occurrence one's, else fixed on
  occurrence two; their limits where the recorded placement is the
  file's (MitCad's values are 0 there) and the limits hold 0, with 0 as
  the position where the rest value is another.
- **Rigid groups** (mitcad#81; the file stores them as as-built joints of
  motion type 11). A `rigid_group` of the occurrences of the group's
  component its members are or are in: members below the top level
  ("include children" lists the members' children too) and inside
  components of other documents move with the occurrence they are in. A
  group with the component's own geometry (an empty path) joins its
  occurrences to it by rigid as-built joints. A member that is an
  occurrence the design no longer has (its GUID is held by no occurrence
  object of the file, the decoder's `unknown_levels`, mitcad#3003) holds
  nothing in the file either: the note counts it, and a group of only such
  members is left out as the file has it ("no geometry: its members are
  occurrences no longer in the design").
- **Joint origins.** A `joint_origin` of the owning component with the
  file's angle and z offset parameters on geometry that gives its frame
  before them (the component's origin point for the designs read, a face
  or edge as above, else a fixed plane), checked against the file's frame
  (`datums`); else the file's frame fixed without the offsets (`partial`).
  Later items can use it as a joint's side.
- **Ground items.** The occurrence's ground flag (the decoder also sets it
  in the occurrence tree); the item is `parametric` without a feature. An
  unground item (the item's `isGrounded` false, mitcad#2706) frees the
  occurrence again (`frees Gear:1 again`): an occurrence ends grounded
  where its last ground item grounds it, as the decoder's tree has it
  (*Ground and unground items* above).
- **Captured positions.** A `capture_position` feature in each component
  whose occurrences the item places, each occurrence at its placement in
  its parent: the file gives the placement of each path in the item's
  component, made relative to the parent path's placement (the same
  item's, else the last captured or stored one). A captured position of
  joints' values lists the joints' values before its placements and is
  read like any other (mitcad#3003); positions with an empty path are
  those the occurrences' placements name at its index. A path level the decoder
  does not find (some designs name a sub-assembly's occurrence by an id no
  occurrence has) is the one occurrence placing the component the next
  level sits in; its id then stands for that occurrence in the item's
  other paths. Positions inside components of other documents and of
  grounded occurrences (MitCad does not move those) are left out with a
  note (`partial`). A position of an occurrence the design no longer has
  (a level of the design whose GUID no occurrence object of the file
  holds and that no other path names) places nothing in the file either:
  the note counts it without making the item `partial`, and an item of
  only such positions is left out as the file has it (mitcad#3003: the
  reported assembly package's top design names occurrences of deleted
  inserts so). The positions inside components of other documents come in
  with their captured position (since mitcad#4025; before, after the
  timeline; `references::plan_inside`), each occurrence at the
  last position that places it, the earlier ones honoured for the items
  between: a position a later captured position (or the design's own
  path through the copy) replaces is told in the note without making the
  item `partial`, and an item of only such positions is left out as the
  file has it ("no geometry: a position of an occurrence placed again
  later …"; mitcad#3003: in the reported assembly package's top design an
  early captured position, once its joints' values were read, had every
  position replaced so and was skipped with no note at all). A position
  whose path names, inside the other document, an occurrence that none of
  that document's occurrences goes by places nothing in the file either:
  told as "a position of an occurrence the other document no longer has",
  without making the item `partial` (mitcad#3120: a sub-assembly's
  captured position names 233 parts of a circuit board document, of which
  the board has 32 now; the 201 others and the components they place are
  in no file of the reference folder). A path whose occurrence the
  document has, but not where the path puts it, is still left out. The features
  are not checked against the end placements: they are the file's
  placements at their points. Where an occurrence's own placements (the
  steps after each item) put it elsewhere after the item than the captured
  position recorded, they win, as they do at the end and for the joints
  between (`captures::follow_own_steps`, mitcad#3057: a geared motor's
  captured position of joints' values records its motor group 58.52 mm
  along the motor's axis and turned 22.1° about it, with the stator its own
  document grounds; the occurrences' placements keep the group on the
  stator, the bearing and gear at their earlier places and no step at all
  for the gearbox's shell and lid; read as recorded, the lid, shell and
  bearing ended 58.52 mm off and the top design's two joints on the lids
  were kept as as-built joints). A level inside a copy is placed relative
  to its occurrence as the same captured position lists that occurrence,
  where it does, not relative to where the occurrence ends (a wheel
  assembly listed 90 mm from where it ends made the side parts inside it,
  where their side assembly has them, read as 94 to 109 mm off). A
  captured position of the timeline still does not move a grounded level;
  one that puts it where the copy leaves it, or where the design's paths
  place it at the end (moved there after the timeline), places nothing
  more than MitCad does and is told without making the item `partial`
  ("a position of a grounded occurrence where it is (it moves nothing)",
  "… where the design's paths place it (it is moved there after the
  timeline)"; mitcad#3057: 10 captured positions of the reported assembly
  package's top design put a wheel's hub, grounded in its own document,
  where the paths through the wheel place it and were skipped as
  failures); one that puts it elsewhere is left out.

The report counts them (`joints`: as joints, their sides on fixed frames
and on components of other documents, kept as as-built joints, as-built
joints, joint origins, grounded, captured positions, rigid groups, left
out). With `MITCAD_IMPORT_TRACE` each joint item traces its time (`a
joint in 0.005 s (sides 0.004 s, 1 definitions added)`).

In the corpus (10 designs with joint items or captured positions; every
joint is rigid, nearly every one joins a fastener or another part
inserted from another document):

| | Joints | As-built joints | Rigid groups | Captured positions | Joint origins |
|---|---|---|---|---|---|
| mitcad#81 | 9: 8 in (6 sides on fasteners and inserted parts), 1 inside another document | 3: all in | 10: 7 in, 3 whose other members are inside another document | 15: 6 in, 8 in without positions inside other documents, 1 left out | 6: all in |
| Before | 9: 5 in, 3 kept as as-built joints, 1 inside another document | 13 (the rigid groups among them, as rigid as-built joints of their first two members): 10 in, 3 inside another document | not decoded | 15: 4 in, 8 in without positions inside other documents, 3 left out | 6: all in |

The joints kept before as as-built joints held where the file places the
occurrences after them: two seemed 4.5e-4 mm off (a rounded offset), one
fastener 12 mm off, against the transforms the file stores, which are
older than the joints. In the corpus a joint item now takes at most 0.02
s (0.05 to 0.18 s before); on a large design (199 timeline items, a body
of 1239 faces and 2981 edges) with twelve rigid joints onto its own
geometry added to it, the first that holds took 0.22 s (reading the
component's faces and edges), the others that hold 3 to 5 ms and those
that do not 1 to 3 ms (2.3 to 3.0 s each before: each definition tried
added, recomputed and taken back, and every face and edge found by its
name).

## Assembly relationships

`relationships.rs` (mitcad#155) brings the file's assembly relationships
in as MitCad's constraint sets (`reference/assemblies.md`, *Assembly constraints*):
what the decoder reads of them (`core/f3d-design/src/build/relationships.rs`,
SCHEMA.md §5.3 `GeometricRelationship`, `TangentRelationship`).

**What the file stores** *(read from the corpora's relationship items: the
occurrence placements the file stores after each item satisfy the decoded
rows)*. A relationship item holds one or more constraints, each a row: the
two sides' occurrences (by their placements), the faces or edges picked
on each side, the points picked on them, an `Offset` or `Angle`
parameter, and a constraint whose data gives the kind of each picked
entity (a point, an axis, a plane or a circle) with its frame in the
component the side's path ends in, and a sense (the frames' z axes the
same way, opposed, or either). Older files keep the same data in the
constraint itself (its class versions 3 to 6) with type codes one
higher. Where the file places the occurrences, two planes hold `(o2 −
o1)·z1 = offset` (side two's plane that far along side one's normal), a
point or an axis on a plane `(o1 − o2)·z2 = offset`, two axes are
collinear, two circles share their axis with their planes `offset` apart,
a centring's two pairs of faces share their middle plane (for two faces
across each other, a wedge's, the plane that halves their angle: a
frame assembly centres a profile on a part's two slanted faces, whose
`center` row MitCad refused until mitcad#4256), and an angle's
axes are at its angle. Of the 282 rows of the corpora (75 in the 37 items
of `MITCAD_F3D_CORPUS`, 207 in 109 items of a second corpus, a backup of
designs), 183 have both sides in the occurrence tree: 125 hold where the
file places the occurrences right after their item, 24 after a later
item that moved them, 34 never (in four large assemblies whose parts
later items moved or replaced). The other 99 have a side inside a
component of another document or on an occurrence that is not in the
occurrence tree. A frame stored as none is the identity (a circle
centred on its component's origin holds so).

**Translation.** One `constraint_set` per item in its component, a row per
constraint (side two `a`, side one `b`; a point or an axis on a plane is
`a`, the plane `b`): two planes or a plane and a circle `align`, a point
or an axis on a plane `align` with the offset above it, two axes (or an
axis and a circle) `align` (concentric), two circles `insert`, a
centring `center` (`a`, `a2` side one's faces, `b`, `b2` side two's), an
angle `angle`; a point or an axis on a plane is that whichever side the
plane is on (mitcad#3674: a row picking side one's face and side two's
point). Each frame goes on geometry of the side's component at the
item's point of the timeline that gives its plane, axis, circle or point
(planar faces through its origin across z, cylindrical and conical faces
about z, circular edges centred on it, spheres centred on it; the one
nearest the point picked on it first; exactly there, else within the
import's geometric tolerance and 1e-5 rad, mitcad#4256: the faces of a
mirrored component were 3.5e-6 mm and 3e-7 rad from the file's frames,
the noise of the placements the mirror is seen through, and two items
had a side on fixed geometry), else on fixed geometry with the
frame (the item `partial`). A side on a component of another document
(an empty component here) is fixed geometry of it with the file's frame;
a circle there has no edge to go on and the row is left out. A side
inside a component of another document whose occurrences are not here
(its document not linked, mitcad#3923) goes on the occurrence of that
component in this design: the placement the file keeps with the side's
faces and edges (SCHEMA.md, `_f3d.context`: where the occurrence they
were picked in is, before the item) gives where the side's own
occurrence is inside it, and the frame and the picked point are taken
there; the side is then fixed geometry of that component, or its geometry
where the document is linked; a side with no such placement is left out.
`flip` and the sign of the
offset come from the references as MitCad resolves them where the file
places the occurrences right after the item (the `constraint_row` query's
frames, moved from where the replay has their paths' occurrences before
the item to where the file places them after it, then measured;
mitcad#3937: before the item an occurrence an earlier captured position
holds is where that position puts it and the others where the file places
them at its end, so the two sides of a row could be measured in different
states, every row between a rail held by a captured position and a part
inside a sub-assembly 254 mm off): planes,
circles and axes must be parallel there (within 1e-5 rad) and the offset
the parameter or its negative (within the import's geometric tolerance,
0.01 mm unless given otherwise, the nearer of the two where both are; until
mitcad#3988 within 1e-4 mm, and an assembly whose own solve leaves its
rows 1.1e-4 to 2.5e-4 mm from holding had them all left out); the offset
stays the file's parameter. Where the file places the occurrences is read from
their placement objects (SCHEMA.md, `_f3d.placements`): the copies an
occurrence pattern made and the paths on inside a component of another
document have objects of their own that name no path, which until
mitcad#3674 could replace the copied or placing occurrence's own (a
profile then shown where its last copy is, a sub-assembly where one of
its parts is) and made rows look as if they did not hold. Relationships
whose sides are parts inside an inserted design move that design's
occurrence, but the file may keep the move only in the objects of the
paths on inside it, the occurrence's own object keeping its insert
(mitcad#3964: a cabinet assembly whose relationships put a device and a
driver on a rail; the rows were 78, 145 and 347 mm off where the import
had the occurrences, each side's frame where the file had picked its face
before the item). Those paths' objects give the occurrence its placement
after the item where they all move it alike, and a pattern's copies of
it where their paths inside are (SCHEMA.md, `_f3d.placements`). The
paths that move after an item move the occurrence alike where the item
moved the whole occurrence *(mitcad#4305: at the frame assembly's
relationship between a profile and a T-nut inside an inserted belt idler,
all seven moving paths inside the idler rise 16.7 mm along the row's plane
normal, the idler's own move; mitcad#4041 had read it as the T-nut's move
inside, but the 43 mm the row was off came from where the replay had the
T-nut inside the copy, see below)*. The file also leaves the paths of parts
inside at their first item where the whole occurrence moved, so a part
inside that stays is no evidence of a move inside.

**Parts moved inside a copy (mitcad#4041).** A relationship may move a
part inside a component of another document rather than the occurrence
placing it; the file then keeps the move only on the path to the part,
which the import's copies do not read. Where a row does not hold with the
part where the replay has it inside the copy (where the last captured
position put it) but holds where the design's next captured position
places it inside (`Captures::next_in_copy`), the row is measured there, and
the occurrence placing the copy (each level of the path above the part)
is made flexible before the set is added ([Flexible
subassemblies](../../model-api/src/reference/assemblies.md#flexible-subassemblies)):
the set's solve moves the part inside it, as the file's relationship
does, not the whole occurrence, and the item's note says so. Before, such a
row was measured with the part where the earlier captured position had it
(a T-nut inside a belt idler 32.24 mm off: "the offset is 102.24 mm there,
the file's 70 mm") and left out; with the part there, the rigid copy's set
would have moved the whole idler.

**Parts inside a copy where the file has them at the item
(mitcad#4305).** A copy's occurrences that the design's captured positions
place inside it start where those positions leave them at the end
(`prefill.rs`), so before the first of those positions the replay has such
a part elsewhere than the file, which keeps it where its own document
stores it. Where a row does not hold with the part where the replay has
it, it is measured with the part where the file has it inside at the item
(`Captures::inside_after`: its last captured placement up to the item,
else its stored placement in its document) before it is measured where
the next captured position places it (above); held there, the set is
added as it is, nothing made flexible. Before, the frame assembly's
relationship between a profile and the T-nut inside the inserted belt
idler was measured with the T-nut where the design's last captured
position has it, 43.08 mm off and turned over, and left out; with the
T-nut where the idler's document stores it, the row holds where the file
places the idler after the item. Joints are measured as before: a joint on
a bearing inside an inserted wheel of a reported package holds where the
copy starts the bearing and not where its document stores it.

**Parts moved inside a copy through an earlier relationship
(mitcad#4511).** A relationship whose rows name no part inside a copy may
still move one there: it moves an occurrence that an earlier
relationship ties to a part inside a copy, and the file slides that part
inside the copy rather than moving the copy. Where the set's solve would
move an occurrence of a copy of another document that the file places
where it is after the item, and a part inside that copy (down to four
levels) is elsewhere than where the design's next captured position
places it inside (`Captures::next_in_copy`), the copy's occurrence (each
level down to the part's parent) is made flexible and the set added
again, at most three times, the first moved occurrence that qualifies
each time (`Relationships::add_flexing`). Such a retry is kept only where
every row of the set holds and no occurrence moves off where it may be;
else the flexible ones are taken back and the reason is the first try's.
The item's note says an occurrence is flexible for it. Before, a frame
assembly's relationship that puts a nut block flush with a second one,
whose axis an earlier relationship holds on a threaded rod inside an
inserted frame, moved the whole frame 1.684 mm with the frame rigid (and
the solve the rest of the frame far off), so its fourth row was left out
and the item partial; the file has the rod 15.28 mm along inside the frame
from then on. With the frame made flexible, its parts' rows (which
disagree by up to 2.5e-4 mm in the file) came into the solve and were
left 5e-4 to 6e-4 mm off, within the solver's tolerance but not the row
check's, until a row holds as well as the solve that placed it has it
([A row holds as well as its solve has it](../../model-api/src/reference/assemblies.md#how-constraint-sets-recompute)).
Now the set comes in whole, the frame flexible for it.

**Checked when added.** The set is added; every occurrence must stay
where it was, where the file places it after the item, or where it ends
(within the import's geometric tolerance and 1e-5 in rotation: the
file's placements and frames agree to a few 1e-5 mm in most designs, to
a few 1e-4 mm in some), else the rows are added one by one and those
that move an occurrence, or that the joint solver cannot hold together
with the earlier ones, are left out with the reason. The set's solve
starts where the replay has the occurrences before the item; rows of
earlier sets that a captured position after them moved off are not
solved again by it (`core/model-api/src/reference/assemblies.md`, "Later solves
leave rows moved off where the Move put them"), so an occurrence the
captured position placed stays there. Until mitcad#4006 they were, and
every set after the captured position pulled a frame and its profiles
4 to 11 mm back toward where those rows held (an assembly with nut
housings put on threaded rods: 16 rows left out). Axes, circles' centres
and points of a row must also meet where the file places the occurrences
(within the geometric tolerance): until mitcad#4006 only their directions
were checked, and a hole made concentric with a rod 20 mm from it there
came in and pulled the part over. Where every earlier row the set's solve
takes holds, a set whose rows hold too is not solved at all. One that
does not hold first moves only the parts on its own rows' sides
(mitcad#4315, "A new set moves only the parts on its own rows"). Before,
the whole loop of rows was solved and made exact, though its rows held
only within a µm. With nothing grounded, that slid occurrences along what
the rows leave free. The frame assembly's relationship of a profile and a
T-nut inside a flexible belt idler needed at most a 0.1 µm slide of the
nut, yet its solve moved the frame's profiles, slides and nut housings
19 µm, and the relationship was left out.

**Where the rows' occurrences start (mitcad#4040).** The occurrences
start the replay at their end placements, which is the file's state at an
item only for those nothing moves after it. Where a relationship's (or
tangent relationship's) set does not hold where the replay has the
occurrences, an occurrence of its rows that nothing earlier
in the timeline placed (it is still at its own placement, its end one),
that the file did not move before the item (every placement it records
for it before the item is one and the same) and that a later captured
position places (so that its end placement comes from there, not from
where it starts) is put where the file places it right after the item
(where the item records no placement of it, where the file has it before
the item; `Captures::start_at`), and the set is tried again. Not where
the file has it before an item that moves it: a part the file inserts
away from the assembly and its relationship puts in place is moved by
the file's own solve along directions the rows leave free too, and the
replay's solve from the insert placement ended 12 to 600 mm elsewhere
along them (nine sets of that assembly were left out when tried so). Its
own placement is set there, where it moves alone (a member of a rigid
group, or an occurrence an earlier row holds, would move others with it:
it then stays where it was); where the set does not hold there either,
the occurrences go back where they were (the sets that came in with the
occurrences at their end placements keep coming in so). An occurrence no
later captured position places keeps its end placement, so that its
bodies end where the file has them also where the relationships that
move it are left out. Until then a nut housing of the frame assembly of
mitcad#3988 sat 7.64 mm along a profile and 25 mm higher than the file
has it at the relationship that places it, and a belt idler sub-assembly
turned over and 220 mm away, where a later captured position puts them:
the sets' solves moved them from there to where their rows hold, off the
file's placements along the directions the rows leave free, and the sets
were left out.

An occurrence a row names that the file records no placement for at the
item and places next by a captured position may also end wherever the
set's rows all hold (the check above): the file keeps nothing of the
item's own move to compare with, and the captured position puts the
occurrence where the file next has it. In that assembly a relationship
moves a magazine 231.36 mm back along a profile; the file's next
placement of it, a captured position's, also lifts it 56.34 mm, so the
solve's place matched neither the placement before the item nor the next
one, though the row's direction is exactly the file's.

**Sets whose rows hold where the file places the occurrences
(mitcad#4233).** Each row is measured where the file places the
occurrences right after the item and also where it places them at the end
of its timeline (each at its last captured placement, else its own). Where
every row of a set holds at both places, the same way (the same flip and
sense of the offset), an occurrence a row names whose next placement in
the file is a captured position's may also end wherever the set's solve
leaves it with the rows holding. The solve starts where the replay has the
occurrence, which is not where the file has it when an earlier item that
moved it is left out: in a room assembly a tangent relationship moved an
occurrence 713 mm and turned it, and it is left out because later captured
positions move the occurrence off it (MitCad's row would pull it back
there at the end). The next relationship's row, two planes coinciding,
holds where the file places the occurrence after it and at the end; its
solve, from where the captured position before the tangent left the
occurrence, moved it 2.33 mm onto the plane, near neither of the file's
placements, and the set was left out. Its place differs from the file's
only along directions the rows leave free, and the captured position after
it puts the occurrence where the file has it, so the set comes in. A
tangent relationship is held so where its faces touch outside at both
places; one that does not hold at the end stays left out.

**Occurrences the file puts back at a relationship (mitcad#4303).** The
file's solve at a relationship item may drop the moves of the last
captured position before it: it records occurrences at the item where it
had them before that captured position, elsewhere than just before the
item (`Captures::put_back`: their origins where they were then, turned
as then or as right before the item). In a frame assembly of the backup
corpus a captured position slides two bearing housings and the threaded
rods in them 20.13 mm along their profiles, a direction every row on them
leaves free, and turns the rods about their own axes (90° and 3.8°),
which the rows leave free too; the file keeps those turns where it puts
the rods back. The next relationship puts a mirrored bearing on a moved rod (and
the file's solve slides it 26.77 mm down the rod's axis, which the row
leaves free too); the relationship after that, which names neither rod
nor housing, has the housings, the rods and the mirrored bearing back
where they were before the captured position, where they end. MitCad's
solves keep a captured position's moves, and no row tells the two places
apart, so the replay's rods stayed 20.13 mm off to the end (the final
body check, which compares bodies in their components, does not see
that), and the two relationships putting the mirrored bearings on the
rods were left out: their solves moved each bearing 20.13 mm from where
it ends. Now, where the replay has such occurrences elsewhere, the item
comes in with a `capture_position` (in each component they are placed in)
putting them where the file has them after it, added before its set, and
its note says how many it put back; where the set does not come in then,
or others would move with them, both are taken back and the item is
replayed as before. An occurrence a row names whose next placement in the
file is such a putting back is treated as one the file next places by a
captured position (the paragraph above): the first mirrored bearing ends
on the moved rod where the set's row holds, 26.77 mm along the rod from
where the file has it, and the next item puts it back with the rod. Of
the backup and main corpora only that design's item does so (a scan of
the files' recorded placements).

The report counts
the sets, rows, rows translated, their sides on fixed geometry and on
components of other documents, the tangent relationships and the rows
left out by reason (`relationships`).

**Occurrences of other documents that relationships move
(mitcad#3994).** A relationship moves the occurrences it ties, and for an
occurrence of a component of another document that only relationships
move the file keeps no new placement: its own placements stay its
insert's and it stores no paths inside it (*Occurrences moved by a part
inside them* above). Where it went is recorded by the placement each
picked face or edge keeps of the occurrence it was picked in
(`_f3d.context`): with the document linked, that placement with the
inner levels' placement in the document taken off (where its import
leaves them) is the occurrence's own, and it was there after the last
earlier item that names it (the relationship that moved it), else after
the item before (`references::context_placements`). These placements
become the occurrence's steps (as the paths inside one do) where they
differ from its stored transform, for top-level occurrences of linked
documents named by relationship rows of the root component; an
occurrence with placements of its own other than its stored transform,
one placed along paths inside it, or one a captured position places
levels inside keeps what the file stores, and a step whose placements
disagree is not taken. In the reported cabinet's backup copy (its five
documents linked from its reference folder) an inserted housing and an
inserted assembly stayed where their inserts put them, 145.1 mm and
347 mm (along x) from where the later relationships picked faces inside
them: row 3 of two relationships did not hold, nor did the three
earlier relationships that moved them (8 of 15 rows left out). Now the
housing is placed 145.1, 153.6 and 78 mm from its insert after the
relationship that moved it, and the assembly first 283.0, 169.4 and
15.5 mm, then 347 mm along x from its insert, inside the box: all six
relationships are parametric, 15 of 15 rows
(`tools/cli/f3d-relationship-contexts-test.cmake`, the check script of the
design's row). Without the documents (the cabinet's
cache copy) the inner levels' placement is unknown, nothing is worked
out, and those three stay skipped as before.

**Which occurrence a set moves (mitcad#4245).** A set's rows between two
occurrences that nothing grounds are placed by the joint solver's rules
(`core/solver/README.md`, *Assembly constraints*): where earlier
constraints relate both sides, the side whose move takes fewer of them
off moves, and the iteration after it moves what the placing moved
first. In an end cap assembly (three versions of one design; nothing
grounded) a tube holder held on a plane of a strain relief part by one
relationship, and the strain relief part held on the end cap by two,
were made concentric (the end cap the row's `a`), and then a face of the
holder put on a plane of the end cap. The file moves only the holder,
from where a captured position left it. The solver kept the holder
(related first) and moved the end cap off its two relationships, then
moved all three part of the way: the end cap and the strain relief part
1.417 mm, the holder 0.74 mm (the second relationship: 6.35 mm and a
quarter turn). Near none of the poses the import accepts, both were left
out ("it moves …"). Now the holder slides along its plane onto the axis,
then turns a quarter turn about it, the end cap and the strain relief
part staying where the file keeps them (synthetic test
`relationship_side_4245_tests`). The import itself is unchanged: the
side order of the rows stays as above, as with both sides related before
the solver's choice does not depend on it.

**Tangent relationships** (the decoder's `TangentRelationship`, a contact
between two bodies). A `tangent` row between the faces of the sides'
components that the file's points lie on, where they are planar,
cylindrical or spherical (MitCad's tangent rows take those), `flip`
tried for a contact inside; else left out with the reason. The three of
the corpora pick a plane and a cylinder: in one design they touch where
the file places the occurrences right after the item (gap 0), in the
other (two versions) they overlap by 0.36 mm there; later items move the
parts apart (31 mm and 6.6 mm at the end), so none holds where the file
places them at the end and all three are left out with those gaps in
the note.

In the corpora (every relationship file, `--time-limit 60`):

| | Items | Rows | As rows | Left out: inside another document | does not hold at the end placements | occurrence not in the tree | circle on another document | the solver cannot hold with the others |
|---|---|---|---|---|---|---|---|---|
| `MITCAD_F3D_CORPUS` | 37 relationships (15 sets: 11 parametric, 4 partial), 1 tangent | 75 | 24 (29 sides on components of other documents) | 30 | 21 | 0 | 0 | 0 |
| Backup corpus | 109 relationships (53 sets: 35 parametric, 18 partial), 2 tangents | 207 | 74 (100 sides on components of other documents, 2 on fixed geometry) | 52 | 51 | 17 | 5 | 8 |

Before mitcad#155 every relationship item was skipped. The rows the
solver cannot hold with the others fix one rotation twice where the
file's frames differ by a few 1e-7 rad (the solver's tolerance is 1e-10
of the size).

## Items without a translation

The decoder names timeline items whose own data it does not read by
their class (`core/f3d-decode/src/classes.rs`, `ITEM_TYPES` and
`ITEM_CLASSES`), and the report says what each does:

- **No geometry**, skipped at once (they never wait for a fallback):
  occurrences (`Occurrence`, the item of a new or placed occurrence,
  named after its component), components inserted from other designs
  (`ComponentInsert`, `Fastener`), pasted and derived occurrences
  (`CopyPasteOccurrence`, `DerivedInstance`), patterns of occurrences
  (`RectangularOccurrencePattern`, `CircularOccurrencePattern`: their
  copies are occurrences of the tree, each placed by its stored transform;
  MitCad has no pattern of occurrences, so they do not follow the
  pattern's quantities and distances), motion links and contact sets
  (assembly relationships and tangent relationships come in as
  constraint sets: *Assembly relationships*), assembly contexts
  (`Context`),
  canvases and timeline groups (`Group`, named by their own name; their
  items follow them).
- **Mesh bodies** (`MeshFeature`, mitcad#1366): the item comes in as a
  base feature of its mesh bodies, the triangles of their containers
  (`ParaMeshGeometry.<uuid>.paramesh`) placed by their records, in its
  component where it stands on the timeline (suppressed when the item is
  suppressed in the file); the meshes no item brings in come in at the
  end, a base feature per component, and one that cannot be read is a
  warning ([*The published format descriptions*](f3d-undecoded.md#the-published-format-descriptions-mitcad154)).
  A mesh body gets the physical material and appearance its record
  names (mitcad#1376, [*Mesh bodies*](f3d-appearances.md#mesh-bodies-mitcad1376));
  the import of the stored bodies alone (`import_f3d` without the
  timeline) brings the mesh bodies in too, a base feature each.
  Later steps on a mesh body whose type is not decoded (mitcad#2899): a
  conversion into a solid (`Convert Mesh`) is tried as Convert Mesh on
  the mesh body brought in, rebuilt as planes and cylinders and else as
  a solid of planar faces, within 0.01 mm, each taken only where the
  file's history after the step confirms it (the step's own settings are
  not decoded); where the stored bodies stand in, the mesh body is
  hidden at the end of the import, as Convert Mesh hides the mesh it
  makes a solid of. A grouping of the triangles into faces says so in its
  report line (a mesh body brought in keeps no face groups); the body's
  container before it, which no record names, is that body before the
  step and is neither brought in nor reported as unplaced. A step that
  moved the mesh body (the decoder's `moves`: a step on that one body
  that stores a move's transform, such as a `Modify` row after an
  inserted mesh) is a Move of the body by the motion the file stores,
  read and parametric: the file places the body where it stands after
  its moves, so the mesh body item brings it in where it stood before
  them (the motions of the moves the replay makes taken back; a move
  suppressed in the file or after the timeline marker is not in the
  placement and is not taken back), and each move step then moves it.
  The history's states hold the solids only, so no state can check such
  a Move: it is taken as the file stores it, and the conversion after it
  checks where the body stands (the reported backplate's move was
  refused by the next state, which cannot show a mesh body, and its
  conversion then made the solid 480 mm from the file's).
- **Changes bodies, not translated**: the history states stand in for
  them (fallback), with the reason in the report. Sheet metal flanges
  (`FlangeFeature`) the decoder does not read ([*Sheet metal*](f3d-sheet-metal.md#sheet-metal) below),
  electronics boards
  (`PCBFeature`) whose record names no extrusion of the board (a board
  that does comes in as that extrusion, and a component mirror as a
  derive, a mirror and the copies taken out: *The package's last four
  fallbacks* below, mitcad#3002).
  A board's holes (`PCBHole<n>`, class `3E2187AA`) are holes: their
  class derives from the hole's and keeps its record (mitcad#2493,
  *Older layouts in an assembly package's documents* below).
  Drafts (`DraftFeature`, mitcad#1363) come in as MitCad's `draft`, one
  per body of their drafted faces: the decoder reads the drafted faces
  (the input slots of role 16), the neutral plane (the slot of role 33:
  a face, or an origin or construction plane), the angle (the parameter
  of role `Angle1`), the second angle (`Angle2`) and the tangent-chain
  flag (SCHEMA.md). The file stores no flip: it pulls along the neutral
  face's outward normal and along a plane's normal, so a face draft is
  MitCad's with `flip` (the reference model of a face drafted 5 degrees
  about the bottom face grows by the wedge, 49 049.86 mm³, as MitCad's
  flipped draft does) and a plane draft is MitCad's without it; the other
  way is a guess the history checks after it. Not translated: a zero
  angle, a neutral group of several faces, and a parting-line draft whose
  parting tool is more than one face (MitCad's draft turns faces about
  one plane; parting-line drafts are not modelled). A parting-line draft
  about one parting face, and a draft with a second angle (whether it is
  two-sided or symmetric is not decoded), come as guesses only the
  history can confirm. The backup corpus' one draft (`fc1b7b7e` item 18)
  is read in full and agrees with the file's own dump of it (the API
  reference: the face, the angle, the tangent chain on, not flipped): a
  cylinder 6 mm across and 1.5 mm long drafted -45 degrees about its end
  face, whose stored state (24.74 mm³) is the frustum that MitCad's
  flipped draft of -45 degrees makes.
  The import passes the stored angle unchanged, and MitCad measures it
  from the pull direction (a drafted cone gets a half-angle of exactly
  the angle). Whether the file's angle on a face that is already tapered
  (a cone, a sloped or earlier drafted plane) is measured the same way or
  added to the face's own taper is not settled by any stored file
  (mitcad#2987): the five `.f3d` corpora hold two drafts, both on faces
  parallel to the pull direction (the cylinder above and the reference
  model's block side), where both readings give the same body. A
  reference model that settles it: a frustum 40 mm across at its bottom
  face and 50 mm high whose cone narrows 10 degrees toward the top
  (39 204.31 mm³), its conical face drafted 3 degrees about the bottom
  face, narrowing toward the top; the stored state is 54 959.18 mm³
  (top 34.76 mm across) when the angle is measured from the pull
  direction and 33 544.13 mm³ (top 16.91 mm across) when it is added.
  Moved faces (`MoveFaceFeature`, mitcad#343) come in as MitCad's
  `move_face`: the decoder reads their faces (named faces, found in the
  history at the item's place) and their motion (the rigid matrix of their
  transform input, as a move's), one `move_face` per body with a free
  move's matrix.
  Embosses (`EmbossFeature`, mitcad#458) come in as MitCad's `emboss`:
  the decoder reads their profiles (their loops, as an extrusion's), the
  face and the parameters by role (`Depth`, negative for a sunk emboss;
  `Horizontal Distance`, `Vertical Distance` and `Rotation Angle`, the
  profiles moved on the face); the import maps the profiles as an
  extrusion's, the face by its point and names, and refuses profiles
  moved or turned on the face (no MitCad counterpart). Both embosses of
  the backup corpus (`547b68ad` item 29, `d73c1f69` item 15, planar,
  sunk) are parametric and verified against the history. An embossed
  text (mitcad#5404) has a text profile source only: the decoder gives
  its sketch and its text (`_f3d_text_profiles` with `whole`: an emboss
  selects a text whole, every letter of it), and the import takes the
  letters' regions, as for an extrusion of a text's letters.
  Bodies derived from other designs (`DerivedContext`) come in as MitCad's
  derives where the documents they come from are found (*Derived designs*
  below); where they are not found among the references (mitcad#4016: a
  design copied away from the designs it was drawn in), a base feature
  of the bodies the file stores for the derive is its translation, as for
  `ExternalDerived` below (parametric, read, where those bodies alone come
  in from its history state; nothing is there to derive from). So is a
  derive whose documents are found only in a file of another version
  than the one the design used (mitcad#4035: a design drawn in an early
  version of another design, kept beside that design's later file) where
  the derive of that version's bodies is not the file's history state:
  the version it derived is not at hand either (`derive_other_version` in
  `core/import-replay/src/derive.rs`; the reference lookup passes those
  documents as `Options::other_versions`). A derive whose documents are
  not found often has no placement for its bodies either (the design the
  derive was made in, which places them, is not at hand); no warning is
  given for it, as the derive needs none (mitcad#4243). Bodies derived from another
  design by the derive's base class (`ExternalDerived`, mitcad#641: its
  record is not `DerivedContext`'s) are static in the source too, as the
  design they follow is not in the file: like the file's own base feature,
  they come in as a base feature of the bodies the file stores for them,
  which is their translation (mitcad#3993: parametric, its inputs read,
  no import note), where those bodies alone come in from their history
  state; a state that brings more (an earlier item off the file's) is a
  fallback with that reason. Copies and cuts of bodies
  (`CopyPasteBodies`) come in as MitCad's except a cut whose body the file
  lost. Bodies aligned by geometry (`AlignFeature`, mitcad#641) come in as
  moves by the motion they made ([*Grid-unit designs*](f3d-history.md#grid-unit-designs-pastes-aligns-counts-and-start-faces-mitcad641)). Bodies moved into a new component
  (`ComponentFromBodies`) come in as MitCad's where the history settles
  them (*Components*), else so.
- Lofts of another class are `LoftFeature`s, translated (*Sweeps, pipes
  and lofts*); points of another class are `ConstructionPoint`s, skipped
  without decoded geometry.

Items of classes still unknown keep the type `?<default name>`
("unknown timeline item").


## A cut pasted into its own component (mitcad#1175)

A cut and paste of bodies (`CutPasteBodies`) whose bodies are the
destination component's already moves nothing: their features went with
an earlier cut. The file may also keep such an item as a copy: in a
reported drill index the blank was cut and pasted into the component it
came from, and the item's own history state holds the blank and a copy
of it, in which the later holes are cut (the blank hidden). The
translation (`ops::cut_paste_command`) asks the item's state
(`Importer::state_is_current`): where it is not the bodies as they are,
the item is a copy in place (a `move` that copies with the identity),
which the usual route checks against the state; otherwise it moves
nothing, as before. Before, the copy was missing, a base feature brought
the file's state before the first hole, and every hole cut that base
feature's body.

A linked sketch curve that then follows the coincident copies of one
edge in two bodies (`linked::prefer_own_body`) follows the copy in the
body whose face the sketch lies on: each projects the same curve, and
without the choice the curve stayed fixed geometry.


## Older layouts in an assembly package's documents (mitcad#2493)

A reported assembly package (83 documents, several levels deep, saved
over many years) had 33 items in its documents that fell back to the
file's bodies (mitcad#2449, which listed the linked documents' own
fallbacks in the report). All were decoder gaps of a few kinds, read now
from the documents' own records (no corpus design has these layouts;
each has a decoder unit test on synthetic records):

- **Older chamfers** (class version 0, builds 2.0.6670 to 2.0.9512): an
  equal-distance chamfer keeps its size as a `leftDistance` parameter,
  one per set, and no set records: the sets and their edges are read as
  a `Distance` chamfer's from the flat input groups (set input, edges,
  holder). Read only where `leftDistance` is the chamfer's only
  parameter role: no file shows the other chamfer types in that layout.
- **Loose sketches** (six generated gears, builds 2.0.6670 to 2.0.20981):
  the first extrusion's sketch has a null feature reference (a zero byte
  where other sketches refer to their sketch feature) and no timeline
  item; the extrusion's profile source names it by its object id (the
  sketch item after the extrusion is another, nearly empty sketch on its
  face). The decoder gives each such sketch as a `Sketch` item of its
  own right before the first item whose profile names it, numbered after
  the timeline's items (`_f3d.sketch_for`, SCHEMA.md), in the component
  its frame names; the replay makes it there and keeps it at that item's
  point of the timeline. Before, the extrusion found no sketch. Its light
  bulb is in its sub-chunk as for sketch classes 15 to 17, with 1 in the
  byte before it (`u32 k | u8 1 | u8 light bulb`) where the sketches with
  a feature have 0; all six are hidden (`sketch::loose_light_bulb`; the
  byte's meaning is read from these six alone).
- **Printed circuit board holes** (`PCBHole<n>`, class `3E2187AA`): the
  class derives from the hole's (`1C037A07`) and the record is a hole's
  after a part of its own, a key point on the board's other face that
  the input list repeats at its end. They read as holes (diameter, tip
  angle, the depth the board's thickness) at the hole's own point, the
  far point left out. Their direction flag is not read (the hole's
  reading after the first null reference finds none in these records):
  the replay tries the direction. Their tip angle parameter holds the
  straight angle's degrees in its radian value (179.9993, the expression
  reading `10313.2 deg`), which no hole could have; the history state
  removes the flat-bottomed cylinder (4.237 mm³ for a 3 mm hole through
  a 0.5994 mm board), so the decoder gives the straight angle: a flat
  bottom.
- **Derive records of class version 2** (two derives, build 2.0.18719):
  no reference between the source GUID and the document GUID, one name
  and 11 bytes before the second placement, and no byte between an
  entity's feature and its count; the rest as in version 3. One of them
  derives the same body of another document at two placements (two
  entities, two hidden occurrences): MitCad's `derive` lists a body once,
  so the replay makes one `derive` per placement of a body
  (`derive::derives`), checked together against the item's state.

Results (the package's own test, `cli.f3d_reported_package`): 33
fallbacks before; 16 after the first four readings (all older chamfers,
loose sketches and the path pattern's record read; the board holes then
stopped on their tip angle and the repeated body, both fixed after).
The items left fall back with these first deviations:

- the path pattern (now read and replayed): its copies' bodies end with
  their centre 2.4 mm off the plane the file's state is symmetric about
  (volume 156013.9 mm³ against the state's 156707.9): the copies run
  one way along the path where the file's go both ways or the other way;
  the decoder reads all three flag bytes 0 (no flip, no symmetry). The
  mirror after it mirrors the pattern's features, so it falls back with
  it;
- the gear ring's third extrusion: 6.4 % more material removed than the
  file's state (its sketch's 148 projected spline curves stay fixed
  geometry: no single edge of the replay follows them; the volume was the
  sketch's merged regions, fixed in mitcad#2557, the fixed splines the
  far end's edges, mitcad#2712 below);
- a rectangular pattern whose second element's chamfer is wider than
  the face it would take away (the kernel);
- the base's Fillet8: each of its three definitions uses its 20 s share
  in the kernel (a rolling-ball fillet over many edges of a stored face
  set), then the item's time is over;
- a delete of two faces whose neighbours the kernel cannot extend to
  close the gap, also on the file's own state before it (the exact
  retry): not noise from earlier items;
- a one-face offset whose kernel result is no solid.

Where the base's time goes: Chamfer3 (31 edges, 1.5 mm) is two kernel
calls, the 31-edge chamfer at once (16 s, which fails: one chamfer
reaches exactly to the far edge of its face, which would end in a
point) and then the edges one by one (19 s, parametric); Fillet8 is the
three 20 s shares above. A document whose derive now reads waits for
the derive's source document to be imported first (one of 218 s, most
of it waiting).
- **Path patterns with the oldest tail** (build 2.0.12670): the compute
  option and the object kind follow the body records directly, without
  the 8 bytes and the `-1`, as the oldest circular patterns'.

## The assembly package's fallbacks, measured (mitcad#2529)

Measured on the package at dev 129c2edb8 (the bundle check's
`cli.f3d_reported_package`, the import with four threads and the serial
one give the same items): **11 items fall back** in all its documents
(42 allowed before, 33 before mitcad#2493); `FALLBACKS_AT_MOST` is 11.
A traced run of the six documents with fallbacks (single-document
imports) gave each its first deviation (the trace's `volume/area/faces@x,y,z`
signatures: mm³, mm², faces and the centre of mass in mm):

| item | first deviation | now |
|---|---|---|
| the base's path pattern | its objects are the earlier rectangular pattern (two elements of four cuts, a chamfer and a fillet). The file makes it in six history states (70 to 75), one per feature for its one copy (the earlier pattern made six for its one copy, the other pattern of it twelve for two); the replay repeats the inner pattern's two elements at the copy, as a pattern of a pattern does in MitCad: 156013.9 mm³ and 854 faces against the state's 156707.9 and 819, its centre of mass 0.24 mm off the plane the state is symmetric about (the copy's own place lies on it) | read: the inner pattern's features once at each copy, a candidate of their own the history checks; still falls back (mitcad#2557, below) |
| the base's rectangular pattern | the same pattern of the earlier pattern (twelve history states for two copies, one set each); its second element's chamfer is wider than the face it would take away (the kernel refuses an invalid shape), also on the file's own state before it (the exact retry) | the one-set candidate is tried too; the chamfer is a kernel case |
| the base's mirror | a mirror of one cut up to a face of the body: Adjust rebuilds its image up to the same face, through the body between them (1867.6 mm³ removed), where the file's state removes 388.3 mm³ and is symmetric again | the cut mirrored as it is (Identical) is tried after the read candidates, a guess the history checks; still falls back (mitcad#2557, below) |
| a derived context | one body derived at two placements: the record's two base features each make an operation, and the item's state was taken from the first (one body) while the second operation, which no item names, adds the other | the item's state is the last of its base features' operations: reads (measured, mitcad#2557) |
| the base's Fillet8 | eight 4.24 mm edges of 1 mm radius at the corners of two pockets: every definition (all at once, one edge at a time) takes its 20 s share in the kernel, also on the file's own state (the exact retry) | a kernel case (time) |
| a gear ring's third extrusion | its sketch has 30 regions where the file's has 32 (16 slots and 16 segments between them): four of the circular pattern's lines (copies near 0 and 22.5 degrees) do not split the ring, so two selected profiles are merged regions (22.16 and 11.08 mm² where the others are 8.256) and the cut removes 477.95 mm³ against the file's 449.13 | found and fixed (mitcad#2557, below): the lines end 1.0 to 1.1e-6 mm short of the ring's outer circle, under the designs' resolution of 1e-5 mm but over the regions' tolerance of 1e-6 mm then |
| a two-face delete | two pieces of one side face; the kernel does not close the gap, also on the file's own state before it | a kernel case |
| a one-face offset | the kernel's offset of the body gives no solid (free edges; the open shell is dropped) | a kernel case: its input measures as the file's state (mitcad#2557, below) |
| a circular pattern of faces | three side faces whose openings are not planar: MitCad's pattern of faces caps their openings with planes (`geometry/src/pattern.cpp`) | a limit of the pattern of faces |
| an electronics board item | not translated: MitCad has no such feature | |
| a component mirror | mirrors a component into a new one: not translated (the stored bodies stand in) | |

The path pattern's path is a straight sketch line of exactly the
pattern's extent (102.59 mm) from the centre of the patterned cut's hole
to a point on the plane the file's state is symmetric about: its copy
lands there whichever way the flags are read (mitcad#2493's suspicion);
what differed was what it copies.

Chamfer3's at-once chamfer (31 edges) still fails where one of its
chamfers reaches exactly to its face's far edge, and the edges one by
one succeed: not changed.

### After mitcad#2529's readings (mitcad#2557)

The bundle check that brought mitcad#2529's three readings in (its
`cli.f3d_reported_package`, the package's report) measured **10
fallbacks**; `FALLBACKS_AT_MOST` is 10. The derived context reads; the
base's path pattern (`no copy of Extrude12 reaches a body`, its other
definitions, the inner pattern's features once at each copy among them,
`not in the file's history`) and the base's mirror (`not in the file's
history`, the Identical candidate included) still fall back: the
untraced check does not say how far their new candidates are from the
file's states, which a traced run of the base's single-document import
gives. The other eight are the table's.

The gear ring's third extrusion is found: its sketch (the ring between
the body's projected circle of radius 17.45 mm and a circle of 15.75 mm
cut by 16 pairs of radial lines, a circular pattern of one pair) is
patterned about the inner circle's centre, which is concentric with an
arc of the body's edges stored 1.06e-6 mm off the projected circle's
centre. The copies are turned about that centre, so their outer ends
lie up to 1.1e-6 mm inside or outside the projected circle; the ends
outside cross it, but four lie 1.00 to 1.10e-6 mm inside, more than the
1e-6 mm the profile regions then took as one point, and those four
lines dangled: 28 pieces of the ring where the file's sketch has 32.
The designs' own resolution is 1e-5 mm (the sketch import's edge
tolerance; the profile faces already heal gaps up to it), and a
curve's end now meets another curve within it
(`core/sketch/src/regions.rs`, `RESOLUTION`): the four lines cut the
ring, the extrusion's 16 profiles are the file's 16 slots (8.256 mm²
each). 9 fallbacks expected, to be measured by the bundle's run.

At first the regions took the resolution as their whole least
tolerance, and the corpus check showed what that does elsewhere
(mitcad#2567): the arrangement takes split points within ten
tolerances as one vertex, so points up to 1e-4 mm apart became one
while each piece keeps its curve's own ends. A nut's extrusion of
another design failed on a profile loop whose pieces are farther apart
than the 1e-5 mm the profile face heals ("it does not connect to the
previous segment of its loop"), and a third design's sketch gave other
regions, its extrusion's inputs inferred and its circular pattern's
result no longer in the file's history. Only the end contact takes the
resolution now; the arrangement's least tolerance is 1e-6 mm again, as
before mitcad#2557, so points merge within 1e-5 mm, the gap the profile
face heals.

The one-face offset ran on bodies whose measures are the file's state's
before it (within the history's exact match, 1e-5 relative: the traced
run had no retry, which runs only where they differ or where the kernel
failed): the input is the file's state, the kernel's offset leaves it
open, a kernel case. The offset's and the delete's kernel failures now
count as such (`kernel_failure`), so that `--retry-bodies replace` runs
them on the state's stored bodies themselves, which is how their kernel
inputs come out exactly for a geometry test case.

### The kernel cases' inputs (mitcad#2573)

The failure dump (`MITCAD_IMPORT_DRESSUPS`,
`core/import-replay/src/dressups.rs`), which wrote only the fillets and
chamfers the geometry kernel failed, now writes the offsets, moves and
deletes of faces (`offset_face`, `move_face`, `delete_face`) it fails
too: the definition, the error and the parameter values in
`<design>.jsonl`, the input body with the face names the definition
refers to as `T<item>-<n>.shape`, and the stored bodies of the history's
states before and after the item nearest to it. Only the kernel's own
failures are written (an open or invalid result, faces its offset
refuses or cannot rebuild the body around, a gap the neighbours do not
close), not a face that was not found or a result that is not the
file's. With `--retry-bodies replace` the retry on the file's state
runs on the stored bodies themselves, so the input the dump writes for
the retry is the file's own state: the exact input of the two-face
delete, the one-face offset and the rectangular pattern's chamfer for a
geometry test case (in the OCCT lab where a port patch is the place).
`tools/f3d-rounding-specs-index.py` keeps its index to the fillets and
chamfers.

Chamfer3's at-once chamfer (31 edges, 1.5 mm) is refused by MitCad's
own check of an unsound result (`overflow_tangent`,
`geometry/src/cutouts.cpp`, mitcad#1260): the chamfer of one of its
edges reaches exactly to the far edge of the face beside it, its contact
touching that edge in a point where another face lies beyond, and the
result built with all 31 edges is not a sound solid; the same edges one
at a time are (19 s, parametric). Whether the touch is within the
import's geometric tolerance (0.01 mm) of the file's state, or the
kernel builds the shared corner when the edges go in together, needs
its dumped input (`T<item>-<n>.shape`) in the lab; not changed yet.

### The fallbacks after mitcad#2557 and mitcad#2573 (mitcad#2599)

The package reports of the bundle-dev-179 and -180 checks (dev with
mitcad#2557's sketch region resolution and mitcad#2573's dump; the
import with one thread and with four give the same items) measure **8
fallbacks**; `FALLBACKS_AT_MOST` is 8:

| item | first deviation |
|---|---|
| the base's rectangular pattern | its second element's chamfer is wider than the face it would take away; the kernel refuses it also on the file's own state before it (mitcad#2529) |
| the base's path pattern | the file copies one set of the inner pattern's features, the set at the path's start (the inner pattern's second element); the replay's seed candidate copies the inner pattern's originals, 54.0 mm away along the inner pattern's direction (below) |
| the base's mirror | its object, a cut that changed nothing in the file, did not come in, and the history's guess rebuilds the earlier cut at the mirrored place through the body: 1867.6 mm³ removed where the file removes 388.3 (below); mitcad#2711 mirrors the earlier cut's tool as it is |
| the base's Fillet8 | each definition uses its 20 s share in the kernel, also on the file's own state (mitcad#2529) |
| a two-face delete | the neighbours do not close the gap, also on the file's own state (mitcad#2529) |
| an electronics board item | not translated: MitCad has no such feature |
| a component mirror | not translated (the stored bodies stand in) |
| a circular pattern of faces | its faces' openings are not planar; the pattern of faces caps them with planes (`geometry/src/pattern.cpp`) |

The gear ring's third extrusion (mitcad#2557's resolution) and the
one-face offset now read.

A diagnosis run of the base's and the delete's single-document imports
with the dump and the trace (`MITCAD_IMPORT_DRESSUPS`,
`MITCAD_IMPORT_TRACE`, `MITCAD_IMPORT_TRACE_MISS`; the dump with
`--retry-bodies replace` for the inputs on the file's own state) gave
the rest. The one-face offset needs no case: it reads.

**The path pattern's first deviation.** Its input is the file's state
(the six faces it changes before it are the file's six). The inner
pattern (the earlier rectangular pattern of four cuts, a chamfer and a
fillet) has two elements 54 mm apart along z; the path, a sketch line of
102.59 mm, starts at the hole of its second element, at z = -25, and ends
on the plane z = 0 the file's state is symmetric about. The read
candidate, a pattern of the inner pattern, copies both elements: the
file's copy at z -13.5 to 13.5 and one more set at z -40.5 to -67.5 (35
new faces up to 2.48 mm from any of the file's; 156013.9 mm³ and 854
faces against the state's 156707.9 and 819). The seed candidate of
mitcad#2529 copies the inner pattern's originals once, so its set lands
at z -40.5 to -67.5, 54.0 mm along z from the file's set (156819.0 mm³,
817 faces; 39 of the file's 43 new faces missing); on the file's own state
(the exact retry) the same 54.0 mm. The file's history states copy the
inner pattern's second element only, the one whose hole the path starts
at. What would read it: a candidate that copies the inner pattern's
features as placed by its element at the path's start (the originals
moved by the inner pattern's own step), which MitCad's pattern objects
cannot name today (a pattern's objects are features, a pattern among them
copied whole, bodies, faces or components: `PatternObjects`,
`core/model/src/features/pattern.rs`). The rectangular pattern of the same inner
pattern (twelve states for two copies) is the same reading; its failing
chamfer runs inside the pattern's evaluation, so the dump, which writes
chamfer and face operation definitions, does not write it.

**A path pattern of one element of the inner pattern (mitcad#2710).** A
path pattern now names it: its `inner_elements` (the numbers of the
inner pattern's elements whose copies it repeats, 0 the originals) keep
the inner pattern as its object and copy only the places those elements
put the originals at (`repeat_inner_elements` in
`core/model/src/features/pattern.rs`). The import's path pattern of a
pattern tries, after the read candidate, the features of each element of
the inner pattern once at each copy (element 0 is mitcad#2529's seed
candidate; at most eight elements), inferred, the history picking the
one the file made. The element nearest the objects' centre the file
keeps comes first: the centre of the material the inner pattern's first
original added or removed in the history, moved by each element's stored
transform. In this design that centre is the hole the path starts at
(z = -25), so the second element comes first; its copies land where the
file's are (`Importer::inner_element_order`,
`core/import-replay/src/ops.rs`). The rectangular pattern of the same
inner pattern is left as it is: its own failure is a chamfer the kernel
refuses (mitcad#2714).

**The mirror's first deviation.** The item before it, Extrude22, the
mirror's object, has the sketch, profiles and end face of Extrude21
before it, so in the file its operation leaves the body as it was (its
history state is Extrude21's) and the replay skips it ("failed in the
file"). The file's mirror then removes 388.30 mm³ (140034.09 to
139645.79 mm³, 803 to 809 faces), and its 15 new faces are the mirror
images of faces the body has on the other side (the whole body's mirror,
a candidate of its own, holds all 15 exactly): the file mirrors the cut
as it stands there. MitCad's candidates rebuild Extrude22's definition at
the mirrored place (Adjust, up to the same end face; Identical, as read):
1867.57 mm³ removed, 12 of their 43 new faces up to 3.00 mm and 8 of the
file's 15 up to 1.25 mm from the other's. What would read it: the mirror
of a feature whose operation changed nothing taking the feature's tool as
the file built it (the profiles up to its end face), which in this design
is Extrude21's cut.

**The mirror's object that changed nothing (mitcad#2711).** The traced
run shows more exactly what the replay did. Extrude22's first definition
cuts one of Extrude21's two regions of the same sketch, up to the same
end face, the same way; it and every other definition either reach no
body ("the extrusion does not cut into any participant body") or remove
material, so the item is skipped with a placeholder. The mirror's decoded
object, Extrude22, then names no feature of the replay ("a patterned
feature was not imported"), so none of the read candidates (nor
mitcad#2529's Identical one) was tried: the history's guess, a mirror of
the latest features whose changes sum to the mirror's, took Extrude21
with Adjust only, which rebuilds its image up to the same end face,
through the body between them (the 1867.57 mm³). Now the replay keeps
each extrusion's definition and, for an item that failed in the file, the
latest earlier extrusion whose tool holds the tool of one of its
definitions (the same sketch, operation, extent, start and direction,
its regions among the earlier one's): here Extrude21. The mirror of the
item mirrors that extrusion, its tool as it is (Identical) first, then
with the compute option read, inferred guesses the history checks
(`core/import-replay/src/unchanged.rs`, `Importer::held_objects` in
`ops.rs`). Extrude21's other region is mirrored with it. On the
original's side that region alone cuts nothing after Extrude21 (a
definition of Extrude22 tried it), and the file's state after the mirror
is symmetric about the mirror plane (its centre of mass on it), so the
mirrored tool is expected to give the file's 388.30 mm³; whether it does
on the other side too, and so whether the fallback count drops to 7, the
package test's run shows.

**The kernel cases as geometry tests.** The dump wrote Chamfer3's input
(the replay's body, which measures as the file's state before it, 1e-13)
and the two-face delete's input on the file's own state. Both are cases of
`MITCAD_GEOMETRY_CASES` (`chamfer-far-edge-touch-at-once`,
`delete-two-face-gap`: the input with its face names, the stored states
before and after, the edge or face names), with the tests
`geometry.chamfer_far_edge_touch_case` and `geometry.delete_faces_gap_case`.
Each keeps its case: while the operation fails, its error must name the
cause (the chamfer's contact touching the far edge of its face in a point
at (34.51, 0, -47.24): an unsound result, MitCad's `overflow_tangent` and
`sound_at_tangent` in `geometry/src/dressup.cpp`; the defeaturing's gap,
with the kernel's alerts and the faces around it printed); once it builds,
its volume must be the file's state after it within 1e-5. Chamfer3 at once
is not changed: whether the touch is within the import's 0.01 mm of the
file's result needs the case run and the chamfer's result there compared
with the stored state after it.

## The package's script: a diagnosis, not a test (mitcad#2738)

`tools/cli/f3d-reported-package-test.py` imports the whole package and
counts over it: the STEP export's solids placed, the fallbacks, the light
bulbs, the joints, the progress total and, with `--compare-serial`, the
differences from an import with one thread. A count over a package whose
import is not finished is a measurement, and the run is long (in a release
check about 26 minutes and 5 GB with `--compare-serial`), so no ctest runs
it. It is run by hand or as an approved diagnosis run; it prints each count
beside the state last recorded in it (`MISPLACED_AT_MOST`,
`FALLBACKS_AT_MOST`, `TOP_NOT_JOINTS_AT_MOST`, `JOINTS_AT_LEAST`), lists
what differs from that state as findings and fails on none of them (its
exit status is 1 only when the package's or the STEP file's import fails,
when nothing can be counted). The counts go into the package's journal
kept with the test files.

Each fix the package's counts followed has a narrow test of its own, on
one synthetic case and with an exact expectation:

| Fix | Narrow test |
|---|---|
| copies show and hide their sketches as their documents do (mitcad#2449) | `core.model.assembly`'s `copy_light_bulbs_tests.rs` (`a_filled_copy_shows_and_hides_the_sketches_as_the_source_does`, `a_component_copied_into_the_design_keeps_its_hidden_sketches`); `mitcad-import`'s `the_copies_of_a_document_show_its_sketches_as_its_import_does` |
| the light bulbs of sketch classes 15 to 17 and of loose sketches (mitcad#2449, mitcad#2493) | `mitcad-f3d-decode`'s `reads_the_light_bulb_of_older_sketch_classes`, `reads_the_light_bulb_of_a_loose_sketch` |
| a grounded occurrence placed along the paths inside it (mitcad#2449) | `mitcad-import`'s `a_grounded_occurrence_placed_along_paths_inside_it_takes_their_placement` |
| the documents imported side by side, the same design as one after another (mitcad#2449) | `mitcad-ffi-bridges`' reference cache tests (`a_document_is_imported_once`, `a_document_another_thread_imports_is_waited_for`, `documents_that_refer_to_each_other_do_not_wait_for_ever`); `cli.import_f3d_references_threads` (the synthetic package with four threads and with one: `mitcad-cli diff` finds no difference, the part imported once) |
| the older layout of references into other documents (mitcad#2492) | `mitcad-f3d-design`'s `older_references_into_other_documents_through_the_redirections`; `mitcad-import`'s `an_occurrence_below_a_component_placed_twice_keeps_its_place_in_its_parent`, `the_paths_through_an_occurrence_place_the_levels_inside_its_copy` |
| board holes' flat bottoms, a derived body at two placements (mitcad#2493) | `mitcad-f3d-design`'s `board_hole_reads_as_a_hole`; `mitcad-import-replay`'s `a_body_at_two_placements_takes_a_derive_each` |
| paths more than one document deep (mitcad#2528) | `mitcad-import`'s `the_paths_more_than_one_document_deep_place_the_levels_there` |
| a pattern of a pattern, a mirror up to an object, a derive at two placements (mitcad#2529) | `mitcad-import`'s `a_pattern_of_a_pattern_also_tries_the_inner_patterns_features_once`, `a_mirror_of_an_extrusion_up_to_an_object_also_tries_it_mirrored_as_it_is`; `mitcad-f3d-design`'s `a_derive_at_two_placements_ends_at_its_last_base_feature` |
| joints of class version 5, older joint states, path levels with text keys (mitcad#2530) | `mitcad-f3d-design`'s `joints_and_ground_items`, `joints_of_other_class_versions`, `joint_state_types_by_slots`, `path_levels_with_text_keys` |
| the body key of symmetric bodies of one height (mitcad#2556) | `mitcad-import-replay`'s `f3d_stored::tests::the_body_key_tells_symmetric_bodies_of_one_height_apart` (moved from the bridges' crate, where it never ran, mitcad#4444) |
| sketch regions at the designs' resolution (mitcad#2557) | `mitcad-sketch`'s `pattern_lines_a_nanometre_short_of_a_circle_still_cut_the_ring`, `a_line_short_of_a_circle_by_more_than_the_resolution_dangles` |
| grounded levels inside copies, a path's level the other document moves (mitcad#2597) | `mitcad-import`'s `a_grounded_level_inside_a_copy_stays_where_its_document_has_it`, `a_path_to_a_level_the_other_document_moves_from_its_stored_place_places_it`, `a_copy_placed_otherwise_than_its_paths_say_keeps_the_stored_test` |
| the progress total of a package (mitcad#2635) | `app.unit`'s `import_item_progress`; `cli.import_f3d_count_items_references`, `_package`, `_dump` |

The fixes still on their way to the package (the base's Fillet8, Chamfer3
and the two-face delete, the one-face offset, the joints of mitcad#2705 and
mitcad#2706, the placements of mitcad#2731) bring their own narrow tests
with them: geometry cases of the kernel inputs, the joints' model and
import tests, the reference tests.

## Projected splines on a swept profile's face (mitcad#2712)

In the assembly package's gear ring, the sketch of the third extrusion
lies on the end face of a body swept from a gear profile, and projects
that face's edges: 148 arcs and 148 splines (four of each per tooth).
The arcs came in as projections; every spline stayed fixed reference
geometry ("no single edge of the replay they follow"). The volume the
extrusion removes was already the file's (the merged regions of
mitcad#2557 were the 6.4 %); the fixed splines were the gap left.

The cause: a spline goes through the chain search (`linked::chains`,
mitcad#389), as the single-edge rule takes lines, circles, arcs and
ellipses only. The single-edge rule keeps the edges in the sketch's
plane where there are any (`linked::choices`), but the chain search had
no such preference. The side face swept from each spline has an edge at
each end of the sweep, and both project onto the same curve of the
sketch: at the spline's start two different edges began, the chain was
ambiguous, and the spline stayed fixed. The arcs' edges have the same
twins, which the single-edge rule's preference settled.

Now the chain search applies the same order as the single-edge rule
wherever several edges start a piece: the edges in the sketch's plane
(a spline edge lies in it when all its poles do), then, of coincident
copies in place in several bodies of the sketch's component, the copy in
the body the sketch lies on (`prefer_own_body`'s rule). Two edges off the
plane that both project onto a curve still name none. A straight edge
counts as a piece of a curve only where points along it lie on the
curve, not only its two ends: a chord between a spline's ends was taken
for a second piece at its start. The unit tests
`a_linked_spline_follows_the_edge_in_the_sketch_s_plane_not_the_far_one`
and `a_linked_spline_on_copies_in_place_follows_the_sketch_s_body`
(`core/import-replay/src/linked.rs`) build the case: a tooth flank swept
down from the sketch's plane, the sketch's linked spline put where the top
edge projects (its inner control points new) and the region an extrusion
names unchanged.

### Fillet8's time (mitcad#2713)

Fillet8 rounds eight concave edges with 3 mm (four corners of each of
two recesses) and fell back when the item's time was over: all eight at
once, one at a time, in another order, each past its 20 s share. The
dressup dump did not write it, because it wrote only definitions the
kernel failed; it now writes a fillet or chamfer cut short by the item's
time or its own (`core/import-replay/src/dressups.rs`). Its input is the
file's state before the item (signature distance 0, the same volume).

**The geometry.** A recess with 45° side slopes, 3 mm deep, lies over a
pocket whose corners are rounded with 2, tangent to the recess's end wall
and to the slope's foot. The recess floor is left only as curvilinear
triangles 2 mm across at the corners (0.86 mm² each, cusps at both
tangent points). Each edge is the concave corner between an end wall and
a slope, 4.243 mm long, ending at that triangle. The file's rounding takes
the triangle away and grows the pocket's corner cylinder 2.24 mm and its
side wall 0.24 mm upward to meet it: 809 faces as before the item, each
corner adding 7.16 mm³.

**Where the time went (before the fix).** Not into OCCT: its fillet of one edge returned in
0.04 s with an invalid result (open, unorientable, a second shell), and
all eight fail in 0.09 s with an exception. At the low end OCCT computes
the end section past the vertex: one contact runs down the end wall to
the pocket's bottom, the other ends on the slope's edge with the pocket
wall. No face holds both, so `PerformOneCorner` hands the end to
`PerformIntersectionAtEnd`, which cuts the rounding only with the faces
round the vertex and their prolongation along an edge. It could not end a
rounding on faces beyond the one it takes away, grown to meet it. MitCad
then takes its way round a narrow face (`past_narrow_faces`,
`over_narrow_faces` in `geometry/src/dressup.cpp`): about 10 s for each
corner and 74 s for the eight at once (a debug build), and its result
continues the floor's plane instead of growing the pocket's walls, with
one face more per corner and about 14 % more volume than the file's. So
the item is not the file's even with more time.

**The fix.** OCCT port patch 2713
(`third_party/vcpkg-ports/docs/fillet-end-on-faces-beyond-2713.md`) ends
such a rounding on the faces beyond the face it takes away, grown up to
it. The two edges between the pocket's corner cylinder and the end wall,
and between the corner cylinder and the pocket's side wall, are prolonged
up to the rounding, and the rounding is cut by the corner cylinder's
surface and the wall's. On the dumped input, OCCT's fillet alone gives:
- each corner valid, 809 faces, 7.1674 to 7.1677 mm³ added;
- the eight at once valid, 809 faces, one shell, 57.340465 mm³ added
  against the stored 57.340536 (1.2e-6 relative), in 0.15 to 0.55 s.

The case is kept as `fillet-eight-corners-in-time` of
`MITCAD_GEOMETRY_CASES` (the input with its face names, the stored states
before and after, the edge names). Its test,
`geometry.fillet_corners_in_time_case`, runs MitCad's fillet on one corner
and on the eight at once: the input's faces; the one corner's changed
surface within the import's geometric tolerance (0.01 mm) of the file's
both ways (mitcad#2877: the 7.16 mm³ a corner adds is the difference of
two bodies of 139 700 mm³, and the analysis library's integrals put the
file's own eight 57.307968 mm³ apart against the lab's 57.340536, so a
volume match within 1e-5 of one corner asks more than the measuring
gives); the eight the file's volume within 1e-5 and well inside the
import's 20 s share. `geometry.port.2713`
builds the same corner on a synthetic block. The OCCT lab has the case
`2713-pocket-corner-rounding` (the dumped body and the synthetic block).
Whether the import now takes Fillet8 as parametric needs the package
imported again: the fix's own runs were OCCT's fillet alone.

### Chamfer3 at once (mitcad#2714)

The dumped case's first deviation is no touch in a point. Six of the 31
edges are rims of holes of radius 1.5 mm whose chamfer's contact on the
floor, the circle of radius 3, runs along the foot of a half-round notch
of radius 3 about the hole (or of a ledge as wide as the chamfer) for part
of the circle and inside the floor for the rest: the floor there is
exactly as wide as the chamfer and is taken away along the notch's foot.
`overflow_tangent` read that coincidence (the gap along the foot is zero
everywhere) as a touch in a point. The geometry kernel failed each rim
alone and the 31 at once (with the contours stopped at turns, as
MitCad's chamfer calls it), on the file's own state before the chamfer
as well: the replay's input measures as that state (1e-13), so the cause
is the kernel, not upstream noise. Port patch 2714
(`third_party/vcpkg-ports/docs/chamfers.md`) makes it build them: in the
OCCT lab the 31 edges at once on the dumped input build in 0.2 s, one
valid solid of 157512.96032 mm³ against the stored state's 157512.96061
(2e-9 relative), the same 782 faces, both boolean differences with the
stored state empty. `geometry.chamfer_far_edge_touch_case` now requires
the chamfer at once to build with the stored state's volume (1e-6).
Measured on the package in the bundle check, not here.

### The one-face offset, kept read (mitcad#2716)

The package's one-face offset (a document's OffsetFaces1, one side face
of its body moved by a distance parameter) fell back in mitcad#2529's
traced run and in the bundle-dev-172 check: the kernel's offset of the
body left free edges and the open shell was dropped. mitcad#2557 measured
its input as the file's state before it, so it was a geometry case then,
not noise from earlier items. In the bundle-dev-179 and later checks it
reads (mitcad#2599's table above), and the traced package run of
mitcad#2597 shows how: its one definition (`offset_face` of that face on
the body by the file's parameter) evaluates in 0.06 s and its result is
the file's state after it (the history match's distance 8.4e-16), as is
the body before it (6.5e-16): parametric, on the file's own geometry. The
face operations merged between those two checks are mitcad#2541 (Replace
Face), mitcad#2547 (Move Face's new edges) and mitcad#2548 (planar faces
moved across a step, faces landing on another face's level taking that
route first); which of them made the offset build was not measured. No
dump is needed: the operation does not fail.

Two things keep it so:

- **Its inputs count as read.** The translation of an offset of faces
  (`core/import-replay/src/ops.rs`, `OffsetFacesFeature`) gave its
  candidate an `unknown` provenance although the faces and the distance
  are decoded fields and the faces are found as Move Face finds its own
  (whose candidates are `read`). It is `read` now where every reference
  the item lists is a face; one that is not a face, or one not decoded,
  leaves it `unknown`. Unit test
  `dressup_tests::a_one_face_offset_comes_in_with_its_inputs_read`.
- **The reported case as a test.** `cli.f3d_reported_offset_face`
  (`tools/cli/f3d-reported-offset-face-test.py`) imports that document
  alone from the package (`import-f3d --design` by its label; it refers
  to no other document) and checks that OffsetFaces1 is parametric with
  one feature, checked against the file's state after it (`verified`),
  without a note, its inputs `read`, and that no item of the document
  falls back. Skipped without the package.

### The rectangular pattern's chamfer: its kernel input (mitcad#2722)

The base's rectangular pattern fails because its second element's chamfer
is wider than the face it would take away, inside the pattern's
evaluation: a pattern applies a fillet or chamfer among its objects again
on the copies of its edges (`repeat_dressup`,
`core/model/src/features/dressup_copies.rs`), on a body that only the
pattern has (the copies of the features before it). The failure dump
wrote fillet, chamfer and face-operation definitions only, so that input
was never written.

The dump now writes it at the kernel's level. While the dump is on, each
candidate is evaluated under a recording of the fillets and chamfers a
pattern's copies fail in the kernel (`mitcad_model::dressup_record`; on
the importer's thread and on each worker, whose records come with its
result); when the candidate fails, each one recorded is a line of its own
in `<design>.jsonl` with `"kernel": true`: the definition the kernel got
(the copies' sets merged, the edge names as on its input, the sizes as
numbers), its error and the candidate's, the elements, the pattern and
the feature, and `K<item>-<n>.shape` the body it was run on.
`…-before.shape` is the stored body nearest to that input among the
item's history states (a pattern's states come one copied feature at a
time; `nearest_state` names it, `sig_distance` gives how near), and
`…-after.shape` the nearest body of the state after it, the file's own
result of the copy. The rounding specs' index and its runner
(`tools/f3d-rounding-specs-index.py`) take the lines as specs of their
own. `state_distances` gives the distance of every state searched, and
with `MITCAD_IMPORT_DRESSUPS_ITEMS` naming the item each state's nearest
body is written (`…-state<q>.shape`), so that the copies can be compared
with the file's state by state: `mitcad-rounding-specs --names-from`
selects the replay's edges by place on such an unnamed state and runs the
chamfer there ([rounding specs](rounding-specs.md)). (`--retry-bodies
replace` does not give the pattern's input on the file's state: the exact
retry of an item of several states starts from the state before its last
one, here with nearly all of the pattern's copies in it already.)

**What the first diagnosis run showed.** The file builds the pattern in
twelve states from the state before it: the six features of the inner
pattern (four cuts, one a round hole, the chamfer, a fillet) copied one at
a time, all six for one of the inner pattern's two sets, then all six for
the other; the faces each adds (10, 11, 1, 2, 1, 12) are the same for both
sets, and the chamfer's copy builds in both (one face each). Every
candidate fails at the chamfer's copy at element 1 with "wider than the
face it would take away": on the replay's input (4 inputs) and in the
geometry tool alone (`mitcad-rounding-specs`, at once and edge by edge).
That input is none of the file's states: the nearest, the state after
three of the copies, is 1.0e-3 off by its signature (volume, area, centre,
faces: 333 faces against 320 and 322 before and after it). The replay
copies the features of both sets interleaved (each feature at both sets,
in timeline order) instead of set after set, and its two sets differ: the
copy of the originals has no faces of the first cut and four sides of the
fourth cut, the copy of the inner copy all ten faces of the first cut and one side
of the fourth, where the file adds the same faces for both.

**What the second run showed: no kernel fault.** With every state of the
pattern written and the replay's edges found by place on them
(`mitcad-rounding-specs --names-from`):

- The replay's copy of the inner pattern's second element (its copy of the
  inner pattern's copy, moved by the outer step) lies exactly where the
  file's first set lies: on the state before the file's chamfer (state 22)
  every one of its 67 edges is found within 4e-7 mm. The chamfer of that
  set's hole rim (1 mm, the rim at (19, -2, -25)), run on the file's own
  state 22, gives the file's state 23: the same 323 faces and the volume it
  removes, 4.93983 mm³, within 5.5e-8 of the file's. The kernel builds the
  chamfer on the file's state: no OCCT fault, no port patch and no lab
  case.
- The replay's copy of the originals (the inner pattern's first element
  moved by the outer step) lies 54 mm from it along the inner pattern's
  direction (its hole rim at (19, -2, -79)); no state of the file has
  anything there (every one of its edges is 5.1 to 19.2 mm from any edge of
  the file's, on every state from 18 to 30). The chamfer fails on that copy
  only: at that place its face is narrower than the chamfer.
- The file's second set (states 25 to 30) touches neither: after the first
  set's fillet (state 24) none of the first set's edges changes again.

So the first deviation is the copy of the inner pattern's first element,
which the file does not make: the file copies the inner pattern's features
as its second element placed them, the reading mitcad#2529 found for the
path pattern of the same inner pattern (above).

**The fix: a rectangular pattern of one inner element.** mitcad#2710 gave
the path pattern `inner_elements`, which choose the elements of a pattern
among its objects whose copies it repeats. The rectangular pattern now
takes them too (`RectangularPatternDef::inner_elements`, evaluated by the
same `repeat_inner_elements` in `core/model/src/features/pattern.rs`).
The import's rectangular pattern of a pattern tries the inner elements
as the path pattern does (`inner_element_order`,
`core/import-replay/src/ops.rs`): after the read candidates, element 0
(the inner pattern's originals once at each copy, mitcad#2529), then
each other element the inner pattern holds and does not suppress, at
most eight, inferred. A rectangular pattern has no point along a path to
order them by, so they came in their order (since mitcad#2846 by the
item's change in the history, below), and the history picks the
one the file made: here element 1, whose copy at the outer step is the
file's first set exactly (above). That the pattern comes in parametric
on the reported package is the bundle check's to measure (not run
here); `mitcad-rounding-specs --new-faces` and the probe of the second
set stay available should it not.

### The two-face delete reads (mitcad#2715)

The two faces are two pieces of one sloped side face of a rail, each the
underside of an overhang at one end of it (y 11.5 to 14.5 and 182.5 to
185.5). The file's delete removes both overhangs (125.3 mm³, 196 faces to
194): the wall below each (the plane y = 14.5 or 182.5) rises to the
rail's upper slope and its top, the two roundings beside it rise to the
top, and the end wall, the steep side face, the upper slope and the top
lose their parts above the gap. On the file's own state the geometry
kernel's defeaturing did not remove either face:

- the slope and the top the wall rises to are not next to the deleted
  face, so the wall's extension above the overhang reached its own bounds
  and was dropped (the rebuild found one 168 mm³ piece, no body);
- trimmed also by those faces, the rounding of radius 2.2 beside the wall
  (its face from -45 to 45 degrees about its frame's x axis), extended all
  the way round, had its seam through its own region and came in two
  faces that cannot share that edge (an invalid body);
- the kernel's final merge then joined, at ten holes along the rail, the
  two pieces of each hole's wall across its seam into an invalid face: the
  rebuild had copied their edges (a tolerance raised by 5e-15 mm), and the
  merge keeps the input's own edges only.

Port patch 2715 (`third_party/vcpkg-ports/docs/defeaturing-2715.md`)
tries a failed delete once more with the extensions trimmed also by the
faces next to the neighbours, puts a whole-round extension's seam opposite
the face, and keeps the input's copied edges where a merge across them makes an invalid face. On the
case `delete-two-face-gap` the delete builds the file's state after it:
53335.658244 mm³ (the file's 53335.658244), valid, 194 faces with the
file's areas and extents (`geometry.delete_faces_gap_case`, the OCCT
lab's case 2715-delete-two-face-gap). The import reads the delete
parametric instead of falling back; `FALLBACKS_AT_MOST` is 7 (the
package's run in the bundle check confirms it).

### The rectangular pattern of one inner element in the package (mitcad#2846)

mitcad#2722's inner-element candidate did not bring the base's
rectangular pattern in on the reported package (four threads): "no copy
of Extrude11 reaches a body". Its trace (the package's run of
mitcad#2832) gives the cause:

- the replay's bodies before the item were the file's state before its
  first operation (state 18; the inner pattern before it read within
  8.8e-11 of its state), so nothing upstream deviates;
- the pattern is twelve operations in the history (states 19 to 30, each
  copy one). Tried from state 18, the item's own start, the six
  definitions came in the order read objects (two axes), the inner
  pattern's originals (two axes), element 1 (two axes); under the
  package's load each took 10 to 14 s, so the first two gave way at
  their share of 10 s, the third ran out the 30 s the own start is
  given, and element 1's definitions were never evaluated there;
- the item was then tried as one whose state comes right after the one
  before it: the replay brought in state 29 (the file's body with every
  copy but the last operation's) as a base feature, and on it every copy
  of the cuts lies in material already removed. That is the "no copy
  reaches a body" of definitions 5 and 6: on that state no definition of
  a pattern of several operations can give the item's state. The
  diagnosis of mitcad#2722 had located the copies on the file's states
  geometrically, not by evaluating the candidate.

**The fix: the inner element the history shows first.** For a
rectangular pattern of a pattern, the import now takes the centre of
the material the item's own operations changed in the history (from
the state before the first of them to the item's state,
`Importer::item_change_centre`) and measures how far each inner
element's place lies from it across the pattern's directions (the
stored vectors, else the axes as the replay resolves them; `CopiesAt`
in `core/import-replay/src/ops.rs`). The place of the inner pattern's
originals is the centre of the inner pattern's own change in the
history less its elements' mean offset, where those only move their
copies (else its first original's change, as for the path pattern).
The elements are tried nearest first; when one element other than the
originals lies clearly nearer (twice as near, `CLEARLY_NEARER`) than
every other element and than the middle of all of them (where the
copies of every element would lie), its definitions come before the
read objects, which copy the originals with it and which the history
can then reject at once. On the reported base element 1's copies lie
on the line of its place along x and the originals' copies 54 mm away,
so element 1's definition is the first one tried from the item's own
start. A design that copies every inner element keeps the read objects
first; with three or more elements all copied the middle one is not
told from all of them, and the order stays as before.

Tests: `mitcad-import-replay`'s `ops::inner_element_tests` (the choice
from the history's centre, with the cases that keep the read objects
first) and `mitcad-import`'s
`a_rectangular_pattern_of_one_inner_element_tries_it_first_from_its_own_start`
(the item's two operations in the history, one attempt allowed: the
inner element's definition gives the item's state from its own start).
Whether R-Pattern2 now comes in parametric on the package, and Mirror4
after it, is for the package's run to measure (not run here);
`FALLBACKS_AT_MOST` is lowered only when it does.

**Before the history's guesses too (mitcad#3029).** The test above
failed from the commit that added it: the checks that showed it passing
ran crate tests built from other trees. Its pattern stores no symmetry,
distance type, compute option or suppressed elements, so its inputs are
not all read and the history's guesses come with its definitions (the
copies of the last extrusions, `Importer::guessed_copies`). Those carry
the volume they would add, and the ranking (`Importer::rank`) puts every
definition whose volume comes within half of a coming state's change
before the definitions without one. From the item's own start the
change is the copies of one inner element, which add what copies of
the extrusion that made the element add, so a guess (Extrude1 along an
origin axis) took the one attempt and the inner element's definition
was tried only from the state before the last operation, where the
first copy is in the bodies already. The element the history shows the
file copies alone is now marked to come before the ranked definitions
(`Candidate::first`), as a mirror's held object is (mitcad#2711). In a
file whose pattern settings are all read no guesses are made, and the
order there is as before.

### The package's last four fallbacks (mitcad#3002)

After mitcad#2846 four items of the package's documents fell back to the
file's bodies. Each now comes in parametric, measured in the import lab
(dev2, each document imported alone with `--design`, traced, 1.12.2026):

| item | cause | now |
|---|---|---|
| the base's mirror (Mirror4) | its object, a cut that changed nothing in the file, is held by an earlier cut's tool (mitcad#2711); the file keeps the mirror's join flag set, and the held-tool candidates passed it on, which MitCad's mirror of features refuses ("combine applies to bodies and patterns of bodies only") | the held-tool candidates join no body (their objects are features): Identical reproduces the file's state after it (6.6e-9) |
| a circular pattern of faces (C-Pattern3) | the three walls of a notch in the side of a ring: their opening runs over the ring's top, its bottom and its round side, and the pattern of faces capped openings with planes only | an opening on one curved face of the body is capped with that face's surface; one over several faces takes the body with the faces removed (its neighbours extended over the gap, as Delete Face does) less the body (`reference/solid-features.md`, *Patterns of faces whose openings lie on a curved face*): verified |
| an electronics board (Item1) | the board item has no item tail and was not translated | its record names the board's own extrusion first (an extrusion record no timeline item lists, with the tail the history numbers the board by, named `Board`: the outline sketch's profile by the board's 1.20 mm); the decoder gives the item as that extrusion at its place, its outline sketch as a sketch item before it (`build/boards.rs`), on the plane its own sketch feature's plane input names (mitcad#3162; before, on a fixed plane in its place): verified. The packages on the board come as their own extrusions (each in its package's component, the board item's parts in the table of item parts, with its outline sketch before it; mitcad#3516; before, from the stored design) |
| a component mirror (MirrorComponent1) | not translated | below |

**Component mirrors.** The item mirrors occurrences of one component into
a new component; the occurrence tree places the new component once for
each (the derived-instance item after it places nothing of its own). Its
record names the mirror plane as a frame input (its third column the
normal, its fourth the origin), the mirrored occurrences and the
component creation, which names the new component through one object
(`core/f3d-design`, `build/mirror_component.rs`: `mirrorPlane`,
`mirroredOccurrences`, `createdComponent`). The replay
(`core/import-replay/src/mirror_component.rs`) puts three features into
the new component: a `derive` of the mirrored component's bodies (linked,
so they follow it), a `mirror` of the copies about the plane as the new
component sees it, and a `remove_body` of the copies. The copies are seen
through one mirrored occurrence and the new component through the
occurrence of it whose origin lies where the plane reflects that one's
(in the reported design four parts 13 mm apart, the plane 5.9 mm below
them: each new occurrence 11.8 mm below its part). The file keeps no
state of its own for the item; the new component's three bodies match the
file's at the end (volumes within 1e-8 mm³, centres within 1e-7 mm). One
of them has 15 faces against the file's 13, as the mirrored part's own
body has in its own document's import (the same volume): a difference of
that document's replay, not of the mirror.

**A mirrored assembly (mitcad#4256).** In a frame assembly of the backup
corpus the item mirrors two occurrences of an inserted bearing assembly
(another document: a housing component, and a bearing sub-assembly of a
ring, balls, a retainer, seals and two set screws) across a plane 500 mm
above them. The file names only the new top component; the occurrence
tree places a mirrored component for each component inside, at the
images of their occurrences. The import had made the two mirrored
occurrences occurrences of two components (the copies made for
occurrences arranged differently inside), and the item fell back to the
stored bodies ("it mirrors occurrences of several components"). Now the
mirrored tree and the new one are walked together from the pair of top
occurrences: the occurrences inside each pair where the plane reflects
the mirrored one's origin onto the new one's (the first in order where
several do, as the four parts at the sub-assembly's origin), and each new
component whose mirrored one has bodies gets the derive, the mirror and
the copies taken out, its copies seen through the paired paths: six new
components here. Occurrences of several components are taken when each
has an image among the new component's occurrences (copies of one
component of the file); otherwise the item falls back as before
(`core/import-replay/src/mirror_component.rs`; unit test
`a_mirrored_assembly_s_occurrences_pair_by_their_reflected_origins`).

Tests: `geometry.transform` (`test_tools_of_faces_on_a_round_body`: a
slot capped by the bar's cylinder, a notch along the bar's length by its
faces extended), `mitcad-f3d-design`'s
`a_board_item_comes_as_its_boards_extrusion` and
`a_component_mirror_reads_its_plane_occurrences_and_new_component`,
`mitcad-import`'s
`a_mirror_of_an_extrusion_that_changed_nothing_mirrors_the_tool_that_holds_it`
(the join flag set), `mitcad-import-replay`'s `mirror_component::tests`,
and the narrow tests on the package's documents
`cli.f3d_reported_package_mirror_held_tool`, `_face_pattern_notch`,
`_board` and `_component_mirror`
(`tools/cli/f3d-reported-package-items-test.py`). `FALLBACKS_AT_MOST` is
0, for the package's run to confirm.

## A text's number taken by a linked curve's new point (mitcad#3358)

A reported design (a bench vise) ended in a "Stored bodies" step: two of
its sketches with texts were refused, "text t56 has the id number of
p56: curves, points and texts share one numbering" (mitcad#1485's
check). The sketch's translation (`sketch::translate`) numbers its texts
after the file's points and curves; a linked curve put on a chain of the
replay's edges (`linked::resolve_chains`, mitcad#389) then made its new
points (a spline's inner control points) after the highest number among
the entities only, so the first new point took the first text's number.
Now the new points are numbered after the texts too. The unit test
`new_points_of_a_linked_spline_take_no_text_s_number`
(`core/import-replay/src/linked.rs`) builds the case: the spline of
`a_linked_spline_on_a_chain_of_edges_becomes_one_projection` beside a
text numbered after it, its new control points numbered after the text.

### The vise's stored screw, its texts and its groove (mitcad#3358, second round)

With the texts read, the vise still ended in "Stored bodies", for three
causes found in order:

- **The stored screw came in as an open sheet.** Two faces of its modelled
  thread are `helix_spl_line` flanks whose line has a tangential component
  (`line[1]`, 0 in every file seen before), which the converter refused,
  so the shell had two holes: the file seemed to have two solids against
  the replay's three, and the final comparison replaced them all (it also
  left 19 of the 34 history states unbuilt). The tangential component turns
  each helix of the ruled surface: `(1 + line[0] u) r(v) + line[1] u r'(v)`
  is the helix of the axes `(1 + line[0] u) major + line[1] u minor` and
  `(1 + line[0] u) minor - line[1] u major`, still linear in `u`
  (`helix_line_surface` in `core/asm/src/convert.rs`; on a tapered helix
  it is still refused). The stored screw now builds as a valid solid of
  243 faces (21080.43 mm³), and the history locates the deviations. The
  bodies-only report (`mitcad-cli import-f3d --bodies-only`) now lists the
  converter's issues under a body that has any (`not read: surface …`).
- **Texts drawn in the design's context lay 0.7 mm off their faces.** The
  decoder gives the root component as the owner of the sketches with the
  texts on the jaw and the screw (and of the base's), but the history keeps
  no bodies of the root, so the owner is dropped and each sketch follows
  the extrusion that uses it into its component. Its frame is in the root's
  coordinates, the jaw and the screw are placed 0.7049 mm along X, so the
  sketches came in on fixed planes beside the faces ("its face was not
  found"), their linked curves fixed, and the cuts missed the bodies. Such a
  sketch's frame is now moved into its component's coordinates by the
  inverse of the component's placement at the sketch's first user, as a
  copy of a root sketch is moved (mitcad#86;
  `Importer::root_sketch_placement`, `Components::in_root_at`). The
  sketches now lie on their faces with every linked curve a projection
  (26 of 26, 6 of 6; 14 of 17 on the jaw), and the three text cuts verify
  against the history. Unit test:
  `a_root_sketch_put_into_a_placed_component_moves_into_its_coordinates`
  (`core/import/src/tests/component_tests.rs`).
- **The jaw's groove kept its linked curves fixed.** Each line of the
  groove's profile lies on the projections of both ends of one wall of the
  base's channel, two edges of one body that bound one face; the
  projection rule took that for two sources and kept the curve fixed, so a
  change of the base's thickness left the groove where it was. When all
  the candidates are edges of one body seen through one occurrence that
  share a face, the face runs along the sketch's normal between them and
  they project alike wherever the wall goes: the curve follows the one
  nearest the sketch's plane (`linked::one_wall`; edges of several bodies,
  or of one body with no face in common, stay ambiguous). The groove's 8
  linked curves are now projections. Unit test:
  `a_curve_on_both_ends_of_one_wall_follows_the_nearer_end`
  (`core/import-replay/src/linked.rs`).

`mitcad-cli import-f3d --set name=expression` (repeated) changes
parameters of the imported design and recomputes it before it is saved and
reported, for the import lab, whose runs take an import command only.

| the vise | achieved / target |
|---|---|
| placements correct | 3 / 3 |
| features parametric (of the items with geometry) | 53 / 53 (5 items without geometry or of an undecoded type skipped) |
| feature inputs read | 34 read, 2 inferred, 1 unknown (before: 32, 2, 2) |
| history states rebuilt / items matched against them | 34 / 34, 33 items (before: 15 / 34, 14 items) |
| sketches on the right plane | 16 / 16 (before: 13, three on fixed planes beside their faces; the 4 planes made to carry sketches now carry copies into other components only) |
| linked curves as projections | T groove 8 / 8, Sketch2 26 / 26, Sketch3 6 / 6, Sketch5 14 / 17, Sketch1 5 / 8 |
| stored bodies replacing the replay at the end | none (before: all three bodies) |
| stored-body steps in the timeline | 1 (`Base1` after the base's text cut, item 44) |

Still open:

- The base's text cut (item 44, a two-line text in a box) removes the
  file's volume exactly (42.9626 mm³) but its new faces lie up to 0.4 mm
  from the file's, so it matches only within 1.0e-5 and a base feature
  brings the base to the file's state after it. The letters' layout
  differs: the screw's "8 mm" text lies about 1.95 mm off in height (its
  box, 6.65 mm wide, is the file's fit to the letters' outlines, narrower
  than the advance widths, 7.0 mm, at which the layout wraps it onto two
  lines), and the jaw's text has 378 of its 1037 new faces up to 0.1 mm
  off. Laying the texts out without kerning moved the base's text closer
  (one small face off instead of 72.9 % of the new area) but the jaw's
  further (806 faces off), so kerning is kept. Needed: a box text laid out
  as the file does (no wrap within the box the file fits to the letters).
- Parameter changes (`--set`): the jaw's height 25 -> 30 mm and the
  clearance 0.3 -> 0.5 mm rebuild without a failed feature. The base's
  thickness 8 -> 10 mm still breaks the jaw: the groove now follows the
  channel, but the solved groove sketch then bounds other regions (the one
  the jaw's extrusion names, bounded by the channel's top line, the offset
  and the jaw's outline, becomes one of the offset's lines and the
  outline's top), so the face the Jaw sketch lies on is gone. The base's
  length 120 -> 144 mm and the jaw's thickness 12 -> 14 mm rename a region
  of the Jaw sketch (a curve then bounds it), and Fillet3 and Fillet4 (and
  As-built1 for the thickness) lose their edges. The screw's diameter
  12 -> 14 mm fails the two threads with their misfit in words (their M12
  size is the file's own). The base's changes are moreover overwritten by
  `Base1` while it stays.

The narrow test `cli.f3d_reported_context_texts`
(`tools/cli/f3d-reported-context-texts-test.py`) imports the design from
`MITCAD_F3D_REPORTED`: no item falls back, the stored bodies do not
replace the replay, each body within 1e-6 of the file's volume, the
screw's text sketches and the groove with every linked curve a
projection, and the jaw's height and clearance changes rebuilding.

### The vise's box texts laid out as the file lays them out (mitcad#3554)

The base's text cut (item 44) removed the file's volume exactly, but its
faces lay up to 0.4 mm from the file's, so `Base1` brought the base to the
file's state after it. Measuring every new face of the four text cuts
against the file's states (both sides, all faces) placed the file's
letters: the layout differed in two ways, and in nothing else (the
letters' shapes, their advances with the font's kerning, the lines'
heights and spacing were the file's to 0.01 mm).

- **Where a line breaks.** The base's box is 25.0 mm wide; its second
  paragraph "To hold or not to hold" (capitals 5 mm) wraps in the file as
  "To hold / or not to / hold", although the outlines of "or not to" are
  25.136 mm wide; MitCad wrapped by the advances (25.63 mm) and made "or
  not / to hold". The screw's "8 mm" (outlines 6.692 mm, advances
  6.985 mm) stands on one line in its box of 6.646 mm. A text in a box that
  aligns by its outlines (`cap_height` without `pen_align`, the `.f3d`
  import) now wraps by its outlines, a line kept whole while they overrun
  the box by at most a twentieth of the em (`FRAME_OVERRUN`; the file's two
  cases overrun by 0.020 and 0.017 em, the next word by far more).
- **How the lines align.** Each line was centred in the box by its own
  outlines. In the file the lines centre on each other by their advances
  (the four lines of the base on one point to 0.001 mm), and the block
  centres by the outlines of the lines that fit the box: on the base that
  is "To hold" alone ("or not to" overruns the box and does not count), so
  the lines' common centre lies 0.1705 mm right of the box's centre; on
  the jaw all four lines fit, the widest ("Or...was it the other") sets
  it, 0.104 mm left of the centre, and the first line comes 0.013 mm from
  where centring by its own outlines put it, as the faces measured. A
  single line is centred by its outlines as before
  (`sketch::text::block_starts`).

Tried and not the cause: the line gap of the font between the lines (the
font's own line spacing instead of its ascender and descender: the base's
text then lay 0.4 mm off); a layout width stored with the text (the
record's tail after its placement holds two 1.0 values and nothing else).

With these the four text cuts lie on the file's faces, the base needs no
stored-body step, and the vise imports with every body the file's
(volumes within 6e-8 relative; the base's faces 433 against the file's
419, as the screw's and the jaw's already differed in count).

| the vise | achieved / target |
|---|---|
| placements correct | 3 / 3 |
| features parametric (of the items with geometry) | 53 / 53 |
| feature inputs read | 34 read, 2 inferred, 1 unknown (unchanged) |
| sketches on the right plane | 16 / 16 |
| linked curves as projections | T groove 8 / 8, Sketch2 26 / 26, Sketch3 6 / 6, Sketch5 14 / 17, Sketch1 5 / 8 (unchanged) |
| stored-body steps in the timeline | 0 / 0 (before: 1, `Base1`) |
| parameter changes rebuilding without a failed feature | jaw_h 1 / 1; clr, base_t, base_l, jaw_t: open; screw_d: decided (below) |

Parameter changes (`--set`), with the base now parametric to the end:

- **jaw_h 25 -> 30 mm** rebuilds; the jaw grows.
- **screw_d 12 -> 14 mm**: the holes in the base and the jaw grow and the
  screw's face is Ø14 mm; the two internal M12 threads fail with their
  misfit in words ("the thread's size M12x1.75 does not fit its hole: …
  the size does not follow the hole, so choose one that fits"). Decided
  from the file: the thread record keeps its size as its own (a
  designation and its diameters, no parameter or expression behind them),
  so the size does not follow the hole; the failure in words is the
  answer. The screw's own modelled thread sizes its face to the M12 crest
  and warns.
- **clr 0.3 -> 0.5 mm** (open; before, `Base1` overwrote the base after
  the text cut and hid it): the base's hole (`screw_d + 2 * clr`, made
  narrower by OffsetFace1 by a fixed amount) is then 0.4 mm wider than the
  thread's minor diameter, so the modelled thread fuses a ring (its band)
  between the hole and the crest. The ring's flat end lies on the base's
  end face; the thread names it after its piece (`low_thread(…)#0`), and
  the next rounding joins the two coplanar faces into one whose edges are
  named after the thread's piece. Chamfer1 and Fillet3 then find no edge
  of `F2:side(c7…)`. Needed: the joined end face keeps the body face's
  name for its edges (or the band's end is no piece of the thread where it
  lies on a face of the body). Ordering the joined face's names in
  `join_same_surfaces` did not reach it (the rounding names its result's
  faces again from its input afterwards); not settled here.
- **base_t 8 -> 10 mm** (open, as in mitcad#3358): the jaw's Extrude1 finds
  both regions of the groove sketch it names as one region bounded by the
  offset lines and the jaw's top, and the face the Jaw sketch lies on
  (`F14:side(c39[c38,c40])`) has no counterpart: no side face of `c39` is
  left on the body, so the renamed-face rule (mitcad#272) finds nothing.
- **base_l 120 -> 144 mm, jaw_t 12 -> 14 mm** (open, as in mitcad#3358):
  the Jaw sketch's region is found again in pieces, and Fillet3 and
  Fillet4 (and As-built1 for jaw_t) lose their edges.

The narrow test `cli.f3d_reported_context_texts` now also checks that no
stored-body step is left, the screw's diameter change failing exactly the
two threads with the misfit in words, and the clearance change failing
exactly Chamfer1 and Fillet3 (to be updated when they rebuild). Unit tests
of the layout: `core/sketch/src/text_wrap_ink_3554_tests.rs`.

### The vise's clearance and base thickness (mitcad#3554, second round)

- **clr 0.3 -> 0.5 mm** (the regression once `Base1` was gone): the
  rounding after the base's thread (Fillet1) joins coplanar faces
  (`join_same_surfaces`), and it joined the base's end face with the flat
  end of the thread's band into one face holding both their names:
  `[F11:low_thread(F9:side(c13))#0, F11:thread(F9:side(c13))#33, …,
  F2:side(c7[c6,c8]), …]`. A face's names sort and its edges are named
  after the first, so the end face's edges became the thread's. A joined
  plane that holds both a thread's piece and a face of the body now keeps
  the body face's names only (`body_face_over_thread_end`,
  `geometry/src/face_join.cpp`); with clr 0.3 the band does not exist, so
  nothing the file names is lost. Chamfer1 and Fillet3 find their edges,
  and the base comes out as with clr 0.3 (the thread's crest and roots
  decide the hole). Test: `geometry.join_thread_band_end`.
- **base_t 8 -> 10 mm**: the groove sketch's neck rectangle (c37–c40,
  1 mm high) shares only its corner p17 with the clearance offset, its
  height a point distance from that corner. The seed (mitcad#641) moved
  the offset 2 mm up with the channel, p17 with it, but not the rectangle:
  its stored top then lay 1 mm below p17, the distance held, and the solve
  kept the rectangle there, below the offset. The jaw's Extrude1 took the
  groove's two regions as one, and the face the Jaw sketch lies on was
  gone. The seed now moves the sketch's own geometry that hangs on a moved
  point of the results (through shared curve ends, none of it fixed or a
  reference, every result point it reaches moved alike) by the same shift
  (`offset::carry_attached`); the solve keeps it on its side. base_t 10
  rebuilds without a failed feature, the base 86 999.96 mm³. Unit test:
  `a_post_on_an_offsets_corner_stays_on_its_side_when_the_source_moves_past_it`
  (`core/sketch/src/offset_carry_3554_tests.rs`).
- **base_l 120 -> 144 mm and jaw_t 12 -> 14 mm** (open, the file's own):
  the Jaw sketch's outline hangs on c18–c21, four lines on the face's
  outline that the file keeps fixed (its fixed flag set, its linked flag
  not: not projections; their linked twins c31–c34 follow the face), the
  jaw's anchor p6 the middle of c20. The groove's length is
  `base_l - jaw_t - 15 mm`, so its end moves while the jaw stays where the
  fixed lines put it: the edges Fillet3 names between the groove's end and
  the end of the jaw's Extrude3 are no longer edges of the body (not a
  renaming: the faces no longer meet), and Fillet4 follows Fillet3; with
  jaw_t the groove's end (c33) also cuts the jaw's region in two, Extrude2
  takes both pieces, and As-built1's origin, a piece of the region's start
  face, is gone. Making the jaw follow would need the fixed lines to be
  linked to the face, which the file does not say.

| the vise's parameter changes | rebuilds without a failed feature |
|---|---|
| jaw_h 25 -> 30, clr 0.3 -> 0.5, base_t 8 -> 10 | 3 / 3 |
| screw_d 12 -> 14 | decided: the two M12 threads fail with the misfit in words |
| base_l 120 -> 144, jaw_t 12 -> 14 | 0 / 2 (the file's fixed jaw outline, above) |

`cli.f3d_reported_context_texts` checks clr and base_t with no failed
feature and the expected size change, and base_l and jaw_t failing exactly
Fillet3 and Fillet4 (and As-built1), with their size changes.

### The vise's base length and jaw thickness: the file's own (mitcad#3554, third round)

The jaw outline's anchor lines stay as the file stores them: fixed and not
linked (the import adds no link). With base_l 120 -> 144 mm or jaw_t
12 -> 14 mm the groove's end (`base_l - jaw_t - 15 mm`) moves away from the
jaw's end, which the fixed lines keep in place, and the import finds by
their names what is still there:

- **As-built1** (jaw_t) is placed on a piece (`#0`) of the jaw's start
  face; the thicker jaw makes that face whole again, and the body has it
  under the same name without the piece number. A face reference of a
  joint, constraint, mount or other geometry reference (`renamed::face_for`)
  to a piece of a face that is whole again now finds the whole face, when no
  face is a numbered piece of that name any more (`renamed::whole_again`,
  `core/model/src/features/renamed.rs`), as a sketch on such a piece already
  lies on the whole face (`sketch::whole_face`); As-built1 warns "found as"
  and places the joint. Edges and the faces of edges keep their lost pieces
  lost, with their candidates (mitcad#1794: a projection of an edge of a
  piece the shape no longer has stays as it was and offers the pieces).
- **Fillet3** names two edges between the groove's end and the end of the
  jaw's Extrude3. Both faces are still on the body, but they no longer
  meet: the edges are gone, not renamed, and the source design cannot
  round them either (its fixed lines keep the jaw where they keep it here).
  This is the file's own behaviour. Fillet3 is refused saying why (mitcad#3673):
  "an edge is gone: the two faces it ran between no longer meet", the edge
  and its two faces painted; agents read "edge E{…} is gone: its faces …
  and … are on the body but no longer meet" with the edges of its faces as
  suggestions. The timeline as it is now has no trace of the edges; what
  tells them apart from an edge between two faces that never met (a name
  that was never an edge, which keeps "the body has no such edge") is that
  Fillet3 found them in the recompute before the change: each evaluation
  records the edges it found by their names, and the document's result
  cache keeps them per feature for the session (`Cache::found_edges`,
  `core/model/src/recompute.rs`; [the refusal](../../model-api/src/reference/core.md#an-edge-gone-because-its-faces-no-longer-meet)).
  The change runs on the opened design, whose first recompute finds them.
  **Fillet4** rounds edges of Fillet3's faces and fails with it ("an edge
  does not exist because Fillet3 failed").

| the vise's parameter changes | rebuilds without a failed feature |
|---|---|
| jaw_h 25 -> 30, clr 0.3 -> 0.5, base_t 8 -> 10 | 3 / 3 |
| screw_d 12 -> 14 | decided: the two M12 threads fail with the misfit in words (the file's own size) |
| base_l 120 -> 144, jaw_t 12 -> 14 | decided, the file's own: Fillet3 refused (its edges are gone, their faces no longer meet), Fillet4 with it; every other feature, As-built1 among them, finds its references |

Tests: `cli.f3d_reported_context_texts` (base_l and jaw_t failing exactly
Fillet3, its edges gone because their faces no longer meet (mitcad#3673),
and Fillet4; As-built1 no longer among the failures),
`a_piece_of_a_face_whole_again_finds_the_whole_face`
(`core/model/src/features/renamed.rs`), and
`an_edge_whose_faces_no_longer_meet_is_refused_as_gone` with
`an_edge_between_faces_that_never_met_keeps_the_general_refusal`
(`core/model-tests/features-patterns/src/edge_faces_apart_3673_tests.rs`).

### The vise's base length, width and jaw thickness rebuild (mitcad#3771)

Retested with each named size +20 %: base_l 120 -> 144 mm and jaw_t
12 -> 14.4 mm failed Fillet3 and Fillet4 of the jaw (jaw_t also As-built1
on the 0.83.0 release), and base_w 60 -> 72 mm failed Chamfer1 and
Fillet3 of the base. Two causes:

- **The jaw's outline on fixed copies of the face's outline.** The Jaw
  sketch lies on the top of the jaw's slider (the groove extruded
  `base_l - jaw_t - 15 mm`). It holds the face's outline twice: four
  linked lines, which come in as projections of the face's edges and
  follow them, and four lines the file keeps fixed and not linked at
  exactly the same places, created before the sketch's own curves (the
  linked ones after them). The jaw's outline hangs on the fixed ones: its
  anchor point is the middle of the one at the slider's end, its width
  `base_w` about it. So the earlier rounds read the fixed copies as the
  file's own geometry, and the jaw stayed where they were while the
  slider's end moved (base_l, jaw_t) or the slider moved sideways
  (base_w: the jaw then stood 6 mm off the base's middle, which failed
  nothing but was wrong). The copies are earlier projections of the same
  edges whose link was lost when the face's outline was projected again.
  They now follow the edges their linked twins follow (`linked::lost_links`,
  *Fixed copies of linked curves* above). Tried first and ruled out: the
  sketch's frame following the face. The file's frame on the face has its
  origin at the component origin's projection, as the import's own face
  frame does, so the frame does not carry the fixed lines along.
- **A renumbered piece of the base's end face.** The text cut into the
  base's end face leaves the island inside a letter as a second piece of
  that face. Pieces are numbered by their centres. With the base 12 mm
  wider, the main piece's centre moved past the island's, the two swapped
  `#0` and `#1`, and the bottom edges Chamfer1 and Fillet3 saved on `#0`
  were no longer edges of `#0`. An edge between a piece and another face
  that finds no edge finds the one edge between another piece of the
  same split and that face, where only one piece meets it (`piece_edge`,
  `core/model/src/features/renamed.rs`; the same rule mitcad#3768 added
  for a hole's wall, which this branch's own version of it was merged
  into, keeping its check that the named piece is still on the body).
  Both features warn that they found the edge under the other number.

| the vise's parameter changes (`--set`, each +20 % where named) | rebuilds without a failed feature |
|---|---|
| base_w 60 -> 72 (the jaw 12 mm wider and centred on the base: its box's y the base's, -5 to 72 mm) | 1 / 1 (before: Chamfer1, Fillet3) |
| base_l 120 -> 144 (the jaw at the slider's end: its centre 13.947 -> 31.088 mm along x) | 1 / 1 (before: Fillet3, Fillet4) |
| jaw_t 12 -> 14.4 (the jaw ends where the 2.4 mm shorter slider ends: 33.705 -> 31.305 mm) | 1 / 1 (before: Fillet3, Fillet4, on 0.83.0 also As-built1) |
| jaw_h 25 -> 30, clr 0.3 -> 0.5, base_t 8 -> 10 | 3 / 3 (unchanged) |
| screw_d 12 -> 14 | decided as before: the two M12 threads fail with the misfit in words |

| the vise | achieved / target |
|---|---|
| features parametric (of the items with geometry) | 53 / 53 (unchanged) |
| linked curves as projections | Jaw 4 / 4, and its 4 fixed copies follow the same edges |
| final bodies against the file's volume | 3 / 3 within 6e-8 (unchanged) |

Left as warnings (no failure, already there before): with base_t 10 mm,
clr 0.5 mm or jaw_t 14.4 mm, Sketch5 (and Sketch1 for the last two) keep the last geometry of a projected
edge of a thread's end piece whose curves no longer match the source's.

Tests: `cli.f3d_reported_context_texts` (the Jaw sketch's note, base_l,
jaw_t and base_w with no failed feature and the jaw at the slider's end
and as wide as the base),
`a_fixed_copy_of_a_projected_linked_curve_follows_its_edge`
(`core/import-replay/src/linked.rs`),
`an_edge_of_a_renumbered_piece_is_found_on_the_piece_that_meets_the_face`
and `a_renumbered_piece_finds_no_edge_where_it_could_be_several`
(`core/model/src/features/renamed.rs`).

## A profile face of a part placed several times in another document (mitcad#4212)

A suppressed cut of an enclosure's lid takes as its profile the round top
face of a switch inside the circuit board document the enclosure places
(the switch placed several times in the board, each part of the board
stored as a body of its own, the board document without history). Its
definition did not come in ("the extrusion does not cut into any
participant body": the last sketch's regions stood in for the face). Four
causes, each in the real route:

1. The face's names (its own number and its neighbour's) fit faces of three
   of the board's stored bodies: each body numbers its faces from its own
   start, so `find_in_stored` (mitcad#332) left the face unfound. Where the
   reference names its occurrence (`_f3d.context`), the place each body
   gives the face is kept now (`_f3d.candidates`, SCHEMA.md), and the
   replay takes the one face of the bodies of that occurrence's component
   that one of them finds (`resolve_face_candidate` in
   `core/import-replay/src/refs.rs`); other places that find another face
   leave it unfound.
2. The switch's top face is flat but stored as a spline surface: a profile
   face is a plane or a face the kernel gives a plane (`face_plane`, as for
   sheet walls).
3. The bodies of other documents' components are outside
   `Document::bodies` (their import scope): the profile face's body is
   looked up by its shape (`body_scope::shape`).
4. The switch's component is placed several times (once per switch), so
   "its one occurrence" did not exist: the sketch on the face, its
   projection and the regions on it take the occurrence the reference
   found the face in (`hint_path` / `hinted_path`), else the component's
   only one.

The face lies 5.45 mm below the last sketch's plane, so the face-profile
route makes a sketch on the face itself (linked through the occurrence),
its outline projected, and cuts 20 mm from it. The item is suppressed, so
the file's history has no state to check the side against; the side that
cuts into the lid is taken, and the inputs count as inferred.

In the two later versions of the design (`c3e08097`, `bd57969c`) the same
cut is active. It took the last sketch before it (the file's sketch on the
switch face, which the import puts on the neighbouring switch: its plane's
names fit both) and came within 1.4e-4 of its history state, after which
the lid was brought to the file's state. By the face route it comes within
1.3e-10, nothing is brought to the file's state, and the lid ends with 68
faces against the file's 66: the rounded corners of the corner holders and
of the lid's rim stay two cylinder faces each where the file merges them
into one (the same as the rank 81 design's 122 against 120). Tests:
`a_face_whose_names_fit_several_stored_bodies_keeps_their_places_for_its_occurrence`
(`core/f3d-design/src/inputs.rs`) and the design in
`tools/cli/f3d-designs/` (both saves of it, `8ab68f93.txt` and
`64c09d06.txt`).

## The sketch on the switch, and the lid's rounded corners (mitcad#4313)

The sketch before that cut lies on a switch's top face. Its plane's
reference names the face (its names fit the top faces of both switches,
whose tops lie in one plane), and the decoder gave it no `_f3d.context`:
`slot_contexts` read the key objects of input slots (`BODY_INPUT`) only,
and a sketch's plane face sits in its frame input (`FRAME_INPUT`), whose
key object carries the same placement. A frame input that holds one face
gives that face the placement now (`slot_contexts` in
`core/f3d-decode/src/decode.rs`). The import finds the occurrence the
reference is in (`focus.rs`), and of the faces of other components in
the sketch's plane it keeps those seen through that occurrence
(`in_occurrences` in `core/import-replay/src/linked.rs`) before the
sketch's points decide. Here that is the switch the import placed it on
by its points before: the sketch's own reference and the face it projects
both name it, while the cut after it names the other switch's face.

The lid's 68 faces against 66 (122 against 120 in the other saves) were
the rounded corners of the holders and of the rim: each corner's two
pieces lie on one cylinder, the holder's at the parameters -90 to 0
degrees and the rim's at 270 to 360, so the edge between them held two
curves on the one surface, a seam to OCCT's merge, which left them apart.
The face join's move of such pieces into one span of the surface's
parameters (`across_the_seam`, mitcad#2930, in
`geometry/src/face_join.cpp`) joins them; with it the four designs'
replay matches their stored bodies, face counts included. The design
rows say so (`replay matches: yes`, which the design test checks against
the report's `replay_result`). Tests:
`a_sketch_s_frame_carries_the_placement_of_its_face_s_occurrence`
(`core/f3d-design/src/tests.rs`),
`the_face_of_the_occurrence_the_reference_names`
(`core/import-replay/src/linked.rs`) and the rows of `8ab68f93`,
`64c09d06`, `c3e08097` and `bd57969c`.

## A primitive on a face of an inserted design's part (mitcad#4306)

A lid of the corpus (content id `fc1b7b7e`, 22 items) is made round an
inserted design's corner piece. Its four first cylinders stand on faces of
a part of that design: the file's references name the faces of the other
document's stored bodies, and the replay holds that part as the body of
another component (the inserted design's copy). The cylinders fell back:
"the plane or face it stands on was not found". Three causes, each in the
real route:

1. The faces were found (`plane_options`: `F6:end(…)`, its pattern copy's
   `F54:inst1(…)`, `F12:end(…)`), but the primitive family looked for
   their planes only among the replay's own bodies (`refs::planar_faces`),
   where the inserted design's copy is not. A face's plane is now read from
   its body wherever it is (`refs::body_planar_faces`) and moved into the
   item's component by the occurrence the file's reference found it in,
   else its component's only one (`Importer::body_into`,
   `core/import-replay/src/sweeps.rs`). Where no reference resolves (the
   third cylinder's names the face in two places, the original and its
   pattern copy), the faces in the plane its frame gives are looked for on
   the placed bodies of other components too (inferred).
2. A primitive had no way to read another component's body: the model's
   box, cylinder, cone, sphere and torus take `links` now, as a
   construction plane does (`core/model/src/features/primitive.rs`;
   reference/solid-features.md "box, cylinder, cone, sphere, torus"). The
   import gives them (`Importer::primitive_links`).
3. A definition goes into the component of the bodies it names
   (`def_component`); with the plane's body in the inserted design, each
   cylinder went there and the lid's component stayed empty ("-> []" in
   the trace, then "its result is not in the file's history"). The bodies a
   primitive's links name do not count, as for a construction plane.

With them the four cylinders are verified against their history states,
and the items after them that stood on their stand-ins come in too: 18 of
the 22 items are parametric (13 on dev), the inserted component and its
placement skipped. Left:

- Shell1 (2 mm inside, rounded, the split face removed) on the corner
  body: the kernel's offset raises "no parameter on edge" and the cavity
  route fails too. The replay's body before it matches the file's state
  (every item before it verified); one of its roundings (Fillet2) runs
  along an edge 0.008 mm long. Not looked into further in the kernel.
- Combine2 intersects the 1 mm slab of the inserted part's face (Extrude1,
  within 1.2e-7 of its state) with the copy of the corner body made before
  the shell (verified): the replay keeps 355.9 mm³ of the slab, the file
  841.5 mm³. The cut of the same bodies gives the rest (485.6 + 60.3), so
  the boolean puts a 485.6 mm³ piece outside the copy. The slab's start
  face lies on the copy's split face (both on Plane1). Not looked into
  further.
- Combine3 joins the shelled body with Combine2's result and Extrude2's
  body: after the two stand-ins its target and tools do not meet.

Tests: `primitive_links_4306_tests` (core/model-tests/features-construction),
`def_component`'s test in `core/import/src/tests/component_tests.rs`, and
the design's row file `tools/cli/f3d-designs/fc1b7b7e.txt`. The row is
`out of the test` while the three items above fall back (a design known to
fall back tests nothing, mitcad#2739); it keeps the 18 parametric items
for its return.

## Cuts kept as bodies, holes on other components' faces, root sketches on placed sheets (mitcad#4300)

A reported metal design (GitHub #1473; four sheet-metal components, two
cuts across components and a hole from a block of a fifth component) had
every sheet-metal item parametric after mitcad#4267, but three items fell
back. Each traced to where the replay first leaves the file (no item falls
back now; the four sheet-metal components' flat patterns, stored as bodies
of their own, still come in as stored bodies at the end, as before:
mitcad#4318):

- **A sketch of the root on a face of a component placed apart.** The
  file gives the root as the owner of the second cut's sketch; its frame
  is in the root's coordinates, which the import moves into the item's
  component (mitcad#3358). For a sketch whose owner is not decoded as a
  component, `sketch_plane` took any coplanar face of the replay, of any
  component, in that component's own coordinates: the back face of the
  third component's sheet, placed 1 mm away along the sheet's plane, lay
  in the frame's plane, and the sketch went onto it in that component with
  the root's coordinates. The cut in the first component then came 1 mm
  off its holes (a base feature brought the plate to the file's state),
  and its part in the third component cut the wrong material (-27.7 mm³
  against the file's +554.2 mm³, new faces up to 48 mm off). A face of
  another component is now taken there only where that component lies
  where the item's does (`placed_alike`); one placed apart is looked for
  through its occurrence (`linked_face_plane`, mitcad#225), else the sketch
  goes on a fixed plane where the file has it. (Sketches the file gives no
  owner at all keep the old rule: their component may be a guess, their
  frame then the face's component's.)
- **A cut's part that keeps its tool as bodies.** The parts of both cuts
  in the third component (each a feature of the cut's class there, its
  record a cut like the parts in the other components, byte for byte but
  its ids) leave that component's sheet as it was in the file's history,
  and the state holds the cut's tool as bodies of their own: four 12 mm
  and four 10 mm pins, which the design still has at its end. Neither
  definition of a cut reproduces that. Where every body of the replay is
  in the item's history state as it is (within `history::EXACT`, whatever
  their faces) and the state has bodies more (`state_only_adds`), the
  cut's definitions are followed by the same extrusion as a new body,
  inputs inferred and noted (as a join that touches no body, which the
  replay made a new body before). The file's own reason for the new
  bodies is not in the part's record (unsure: it may be the sheet-metal
  component's, the fourth component's parts cut).
- **A hole on another component's face.** The hole, an item of the first
  component, starts on the end face of the fifth component's block; its
  key point inputs name its one point twice. Two coincident hole tools cut
  a face whose two outlines cross (`BRepCheck_IntersectingWires`): the
  decoder now gives a point once (`distinct_points`, within 1e-7 cm). With
  one point, the definition named only the block's face: the hole went
  into the block's component and cut the block too (-50.27 mm³), where the
  file's item takes 0.4085 mm³ off its own component's plate with its
  drill point (4 mm, 118°: the cone's ring outside the plate's 3.3 mm
  hole, π·0.1302 mm³) and the block's change is the hole's part there. A
  feature of the first component cannot name the block's body ("a feature
  works on the bodies of its own component"), so the hole now goes first
  on a construction plane of the item's component, on the item's own
  component's bodies (`hole_on_linked_plane`); the definition as before
  follows. The plane is linked to the face through a placement of the
  face's component (as a construction plane on another component's face,
  mitcad#196) where the hole's points lie on the face there; else it is
  fixed through the points, square to the face. Here the block was moved
  0.21 mm after the hole was made (by a joint later in the timeline), and
  the file's hole stayed where it was made: linked through the block's
  final placement, which the model's links follow, it took 1.25 mm³ off
  the plate; on the fixed plane 0.4085 mm³, the file's. (Its three copies
  share the face's plane at other corners: the points must lie on the
  face, not only in its plane.)

| the reported design | achieved / target |
|---|---|
| items not falling back (of those not skipped) | 100 / 100 (before: 97; 23 skipped as before) |
| modelling items parametric (other than sketches) | 80 / 83, the other 3 partial (fixed construction planes, as before; before: 77, 3 fallbacks) |
| the three items | 3 / 3 parametric: the two cuts' parts with their operation inferred from the state (a new body), the hole with its face found through its point, on a fixed plane |
| feature inputs read (modelling items) | 67 read, 10 inferred, 5 unknown, 1 none (before: 67, 9, 3 and 4) |
| final bodies replayed against the file's | 16 / 20 within 0.001 mm³; the other 4 are the flat patterns, which come in as stored bodies as before (mitcad#4318) |
| sketches on the right plane | 13 / 17 (before: 14, one of them on a sheet face in another component's coordinates, 1 mm off; it now lies where the file has it, on a fixed plane: two sheets' faces fit, mitcad#4318) |

Tests: `cli.f3d_reported_metal_flanges` (extended: the three items
parametric, no item falling back, every replayed final body the file's, no
stored body but the four flat patterns), `a_hole_point_given_twice_is_one_hole`
(`core/f3d-design/src/build/selections.rs`),
`a_state_that_keeps_every_body_and_adds_some_only_adds`
(`core/import-replay/src/features.rs`).

## Relationship sides read from the file's references (mitcad#4985)

Every relationship set came in with its inputs `inferred`: a side's face
or edge was found by the row's frame alone (the planar faces through the
frame's origin across its z axis, the cylinders about it, the circular
edges centred on it), the one nearest the point the file records first.
Two relationship items of two versions of one design (ranks 158 and 161
of the fillet-chamfer class, content ids `de7b8b9d` and `a9e82a9a`, items
152 and 196) came in parametric so, holding where the file places the
occurrences.

**What the file stores of a side.** Besides the frame and the picked
point, each row keeps the side's face or edge as a reference of its own
(`entitiesOne`, `entitiesTwo`): the reference object and the recipe of
names the bodies carry (each entity's tag and the operations that made and
changed it, an edge's two faces and the faces at its ends), and, where the
side is inside a component of another document, the placement it was
picked in (`_f3d.context`). The decoder gave these names alone: it looked
names up in the history only for the features' inputs, so the import had
nothing but the frame to find a side by. In the two items: item 152 makes
two circle edges coaxial, one of a body of an inserted component's
occurrence, one of the design's own body (both edges by their two faces'
names); item 196 puts the axes of two cylindrical faces at an angle, one
on a part's occurrence, one of the design's own body (each face by its
names).

**Now.** The decoder looks the side references' names up as it looks a
sketch's face up (`resolve_relationship_sides`,
`core/f3d-design/src/inputs.rs`): an assembly item has no state of its
own, so in every component's history at the item's point of the timeline.
A face found gets its geometry and a point on it, an edge its middle,
length and ends, both the component whose history has them
(`_f3d.component`), in whose coordinates they are; what is not found keeps
why (`_f3d.found`). The import finds that face or edge among the side's
bodies as a feature's input is found (through the point, within the
import's geometric tolerance; `file_geometry`,
`core/import-joints/src/relationships.rs`), and where it is among those
that give the frame, the side goes on it. A set is `read` where every row
of the item came in, every side on the file's own face or edge, each flip
and offset sense the only one that holds where the file places the
occurrences (an angle that holds both ways round, or an offset that holds
in both senses, is a choice), and no occurrence was made flexible for it
(`set_provenance`). Otherwise it stays `inferred`, and its note says for
each side found by its frame alone what the file lacks for it: the
reference is not decoded, its names are in none of the histories the file
keeps (a face or edge of another document's component: its history is in
that document's own file),
they are in another component's history than the side's, or the face or
edge they name is not on the side's bodies here or does not give the
frame. Tangent relationships are as before.

Tests: `a_relationships_side_references_are_looked_for_and_written_back`
(`core/f3d-design/src/inputs.rs`), `a_set_is_read_where_its_rows_are_the_files_own`
(`core/import-joints/src/relationships.rs`, ctest `core.import-joints`),
`a_plane_on_a_plane_comes_in_where_it_holds` (extended: sides on fixed
geometry are inferred, the note saying why), and
`cli.f3d_relationship_sides_read_de7b8b9d` and `_a9e82a9a` (items 152 and
196 parametric; see below for what each reads).

**The bundle check's run.** In `de7b8b9d`:
- Item 196's side two is a face of a component of another document. The
  decoder finds its names in none of the design's histories: the design's
  file keeps the face's names, but that document's history is in the
  document's own file (which the import reads on its own to fill the
  component, `crate::references`), and the relationship pass does not look
  into that file. So the side is found by its frame, and the item stays
  `inferred` with a note naming exactly that. The cli test expects this.
  Reading such a side would take looking its names up in that other
  document's decoded history, at the version the design inserts.
  (mitcad#5238, below: the side is on one of the design's own components;
  the note's "another document" came from a GUID every reference carries.)
- Item 152's side one is a circle edge the decoder does find in a
  component's history, but the import found no edge of the side's bodies
  through its middle. A closed edge's middle is half way along its
  parameter, opposite its seam, and the replay's seam is often elsewhere.
  Such an edge is now found as a datum's or a fillet's edge is
  (`resolve_file_edge_where`, `core/import-replay/src/refs.rs`: the one edge
  of its length on its circle). The cli test expects item 152 `read`; on a
  failure it prints the relationship-side trace
  (`MITCAD_TRACE_RELATIONSHIP_SIDES`), which gives what the file stores of
  the edge (middle, length, ends, seam, its component) and, for the side's
  bodies, their distance and nearest edges.

### A side on another document's component, and the side's own history (mitcad#5238)

**Which document a side is on.** Item 196's note said its side two was a
face of a component of another document. That was read from the face
reference's document GUID (`_f3d.document`). But the decoder gives every
face and edge reference such a GUID: the design's own entities carry one of
the design's own (`recipe::owner_guid`). So the note was given to any side
the decoder did not find. The reports of both versions show that this side
is on one of the design's own components. The copy under
`MITCAD_F3D_CORPUS` has neither of its other documents at hand (both
`missing`, their components empty). A side on such a component would be
fixed geometry, counted among the sides on components of other documents.
Instead it was found by its frame on a component's bodies, with no side
counted there, and its note was the same.

Now a side is on another document's component only where its GUID is one
of the documents the design places components of (`_f3d.
external_documents`: their `document_guid` or a GUID before their URN;
`of_other_document`, `core/import-joints/src/relationships.rs`). For such
a side the existing pass for entities of other documents applies
(`resolve_external`, `core/f3d-design/src/inputs.rs`). Where that
document's file is here, it looks the side's names up in the history the
other import decodes, at the version at hand (the last state first, then
earlier ones), and gives the face its geometry and point in that
document's coordinates. The relationship pass then finds the face among
the side's bodies, in the occurrence's component, within the import's
geometric tolerance (`file_geometry`), as for the design's own faces. A
side found so counts as read under the same rule as item 152
(`set_provenance`). The note of a side not found now says which case it
is (`unplaced`):
- the design's own face or edge is not found in the history the file
  keeps;
- it is on a component of another document and not found in that
  document's history;
- it is on a component of another document whose file is not here (the
  design's file keeps its names only).

**The side's own component's history.** The decoder looked a side up in
the histories that `Timeline::links` ties to components, each at the
item's point of the timeline. A blob is tied to a component only where no
other blob holds as many of that component's operations (since mitcad#6465
no other blob still without a component: the rule is the import's own,
`link_by_items`, which settles the blobs one after another). The operation
numbers count per component, so the main body's long history also holds
the few numbers of a component of two or three items, and that
component's blob may stay unlinked. Its faces were then never looked
into. The decoder now writes the component of this design that each
side's occurrence path ends in (`occurrenceOne`/`Two`,
`_f3d.component_object`; the item's own component for an empty path). A
side the linked histories do not have is looked for in that component's
history at the item's point, among the blobs no component is linked to
(`find_in_side_components`). The state is the one after the component's
last item before the relationship whose operation the blob holds
(`Timeline::state_of`), else up to 24 states before it. A face found there
gets the component, in whose coordinates its geometry is. The import
takes it only where it is on the side's bodies and gives the row's frame,
so a coincidence of names in another history does not pass.

**Names from after the item.** The decode trace
(`MITCAD_TRACE_RELATIONSHIP_SIDES`) now also prints, for each side not
found, its component and that component's state at the item in every blob
that holds its operations, beside the decoder's reason and the blobs whose
newest states have its names. The bundle run's trace answered where item
196's side two is. Its component's history is linked. At the item that
history is two states before its newest, and the side's names are in none
of the states at or before the item, only in the newest one. A
relationship keeps its sides' names as the component's geometry had them
when it was last solved, and later items of that component had renamed
the face by then. So a side still not found is also looked for in the
states after the item in its component's histories (the linked ones too),
the nearest first, up to 24 states after the item and the newest state
(`later_views`). Its note says how many states after the item it was found
in. The import's check is the same: the face must lie on the side's bodies
at the item and give the row's frame within the tolerance, so a face that
a later item moved or reshaped is not taken.

**Names that fit several faces.** The bundle run still left item 196's
side two unread, and the per-state trace (`trace_side_states`) showed why.
The side is named by its face's own name alone (one entity, one name, no
faces around it). At the item, two faces of its component's history carry
exactly that name, and three in the two states after it. They are not on
one surface, so the face lookup (`find_face_surface`) answered "2 faces
fit the names" in each state. This is the case of a vertex whose names fit
several vertices (mitcad#4134), where the plane the file stores picks
one. Here the row's frame picks. The decoder keeps the geometry of each face
that carries every name of the recipe's first entity (and is next to the
most faces it lists around it; `fitting_faces`, `side_candidates`) in
`_f3d.candidates`. It takes them from the first state that has two or more:
the item's state, then the states after it. The note says which state, and
how many faces. The import (`file_geometry`) finds each among the side's
bodies by its own geometry. `reference` then takes the one of them that
gives the row's frame (`one_giving_frame`), exactly or within the
tolerance. Only that face counts as the file's own reference, and the
side is then read. Where none of them gives the frame, or several do, the
side stays found by its frame alone, and its note says which case it is.

Tests: `a_side_is_on_another_document_only_by_its_documents_guid`
(`core/import-joints/src/relationships.rs`, ctest `core.import-joints`),
`a_relationship_sides_component_history_is_looked_into`
(`core/f3d-design/src/inputs.rs`), and
`cli.f3d_relationship_sides_read_de7b8b9d` and `_a9e82a9a` (items 152 and
196 parametric with their inputs read).
