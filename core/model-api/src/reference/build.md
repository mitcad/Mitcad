# BUILD

The model API reference of profile assemblies, timber construction and casework. [README.md](README.md) lists every topic file.

Each command, query and feature type of this file has one entry: the
BUILD commands and queries their rows in the tables of
[Commands](#commands) and [Queries](#queries) (with the sections the rows
link to), end caps in [End caps](#end-caps), panel joints in
[Panel joints](#panel-joints), fasteners swapped in place in
[BUILD: choosing and swapping fasteners](#build-choosing-and-swapping-fasteners),
casework in [Casework](#casework), a body's grain in
[A body's grain direction](#a-bodys-grain-direction), and each feature
type in the section of its name.

## BUILD: profile assemblies

The BUILD tab (the app: `app/COMMANDS.md`, *BUILD*) places
library parts with a `build` block ([docs/libraries.md](../../../../docs/libraries.md#build-components)):
slot profiles, connectors and their nuts and screws, panels and linear
parts. Everything it makes is ordinary design content: components,
occurrences, features, joints and parameters on the one timeline,
editable with every other command. BUILD adds a part's **source**,
kept once in the design; the **derived part** a placed part's body is
made from; the **bound length**; and the commands and queries below.
Code: `core/model-build/src/` (placement rules, junctions, cut list),
`core/model/src/build/` (what the design file keeps),
`features/derived_part.rs`, `features/bound_length.rs`, `api/build.rs`;
tests `core/model-tests/build-frames/`, `core/model-tests/build-timber/`, `tools/cli/tests/build_*.json`,
`tools/ui-build-test.sh`, and on the generated parts library the ctest
`build.profiles` (`tools/cli/build-profiles-test.cmake`, with
`MITCAD_PROFILES_LIBRARY`).

### Sources

```json
"library_sources": [
  {"id": "S1",
   "library": {"library": "mitcad-parts", "url": "...", "rev": "<commit>", "label": "v1.0.0",
               "component": "p30x30-b8", "path": "profiles/p30x30-b8.mitcad",
               "license": "MIT", "authors": ["Mitcad contributors"]},
   "design": {"sha256": "..."},
   "build": {"role": "profile"},
   "supplier": "Motedis", "part_number": "P30_N8_B", "supplier_url": "https://..."}]
```

A design's top-level `library_sources` (left out when empty) holds each
library part that BUILD placed, once, whatever its configuration row or
length. Each source has:

- its `id` (`S1`);
- the library record (as a component's `library`, [Library parts](linked-designs.md#library-parts));
  its `designation` is the library's pattern (`{L}` and the source's other
  parameters in braces are replaced by each part's values in mm), its
  `config` is left out (each derived part has its own row);
- `name` and `standard`, the component's in the library;
- the part's design text (in a project, a reference into the project's
  store, like a base feature's B-rep, `{"sha256"}`; inline `{"sha256",
  "text"}` in a single-file design). A hand-written file may give the
  design itself as an object in `text` and leave out `sha256`; a design
  whose B-rep data was in the library's store is written as a single file
  with its data inside;
- the manifest's `build`, `supplier`, `part_number` and `supplier_url` as
  they were at that version;
- `rows`: the standards and the suppliers' articles of its configuration
  rows, by the row's name (`{"M8x40": {"standards": ["DIN 7"],
  "supplier_parts": [...]}}`, as the manifest's `rows`; left out when it
  gives none): `{standard}` in a part's designation is its row's, a
  component inserted with options records its row's articles, and the parts
  list gives a BUILD part its row's ([Library rows' standards,
  suppliers](linked-designs.md#library-rows-standards-suppliers)). A
  source saved without them takes them when the same part is placed again
  or updated; until then `{standard}` is the component's and no articles
  are recorded or listed.

A part without `build` can be a source too: the nuts, screws and clamps a
connector or a panel brings are derived parts of their own sources.

A source is read from the library when it is first used (class `remote`,
as `insert_component` with `library`). After that the design needs no
library to open or recompute. A source that no derived part uses
is removed with the last one, in the same edit; a source no derived part
has used yet (one a file brings along) stays until one uses it and that
one goes.

`update_library_parts` takes `{"source": "S1", "rev": "..."}` in its
`changes`. The source takes the other version's design and `build`, and
every derived part made from it recomputes, in one undo step (`Update
Profile 30x30 B8 to v1.1.0`). A change names a source or a component, not
both; one command changes sources or components, not both; a source's
rows are its parts' own (`build_edit`'s `config`). The `library_parts`
query lists each source as an entry of its own ([Library
parts](linked-designs.md#library-parts)).

The parts list (`parts_list`) has `supplier`, `part_number` and
`supplier_url` in every row: a BUILD part's from its source (the row's
own `part_number` first) and its designation with its values. Its
`supplier_parts` are the articles of the row its values match, whether the
row was chosen by `config` or by an option in `parameters`, also after
`build_edit`; none when they match no row (a length that is no row's). An
inserted library part's are as the library gave them when it was inserted
(a component's `library` record keeps them). A configuration row may
have its own `part_number` and `supplier_url`.

A row's `part_number` is the component's own stored `Part
number` (of any set, `Identity/Part number` as Property Sets' standing
row stores it) first; without one, its BUILD or options entry's, then
its library's. An empty number counts as none at every step. The drawing
Bill of Materials table, the Build tab's Bill of Materials window and
`bom_rows`' grouping read this row. The read-only `Library/Part number`
of `property_sets` keeps the entry's own number (none when that is
empty), also when the component's own wins here.

### derived_part

```json
{"type": "derived_part", "source": "S1", "config": "M6",
 "parameters": {"L": "d12"},
 "ends": {"a": {"angle": "45 deg", "tilt": "x"}, "b": {"angle": 0}},
 "operation": "new_body"}
```

The first body of a placed part's component (named `Part<n>`). To make
it, the model:

1. evaluates the source's design with the configuration row `config`
   (the source's default when left out) and `parameters` set ({the
   source's user parameter: a [value](core.md#values)}; a cut-to-length part
   always lists its length parameter); in a closed table an option in
   `parameters` chooses the row, with the row's other parameters ([Options
   of inserted components](parameters.md#options-of-inserted-components),
   "The rows of a closed table");
2. copies its visible bodies in (with `bodies`, only those);
3. cuts its ends.

A library part or a linked design inserted with options
(`insert_component` with `parameters`) is a derived part too: its
component is linked, `link.feature` the derived part, and the source's
rules hold for its values ([Options of inserted
components](parameters.md#options-of-inserted-components)).

- **Values** (`parameters`): each a number in the source parameter's
  unit (a length in mm, an angle in rad), a text (a text option's,
  `'Black'`) or any expression of the design's parameters. A value bound
  to the design's parameters is never moved by the source's rules; a
  constant the rules do not allow is moved, with a warning. A length
  outside the `build` block's limits is a warning of the feature (the
  BUILD commands refuse it).
- **Bodies** (`bodies`): only the source's bodies of these names, in the
  source's order: one part of a library design of several parts
  ([linked-designs.md](linked-designs.md), *Library designs of several
  parts*); every visible body when left out. A body it names that the
  design does not show in the options chosen is a warning; when it shows
  none of them, the feature fails with that reason. Such a part also
  gives the frames of its design's joints, `<feature>:mount(joint.F12.a)`,
  on which a joint between two of its parts joins them.

- **Ends** (cut-to-length parts only):
  - `angle` is the cut's angle from square, from 0 up to (not including)
    90°.
  - `tilt` is the section axis the cut turns about: `x` or `y` of the
    source's section, the cut leaning towards +y or +x; `-x` and `-y`
    lean the other way.
  - The length is the part's outer length, its long point.
    End A is cut at z = 0 and end B at z = L, each by the plane through
    the section's outermost edge on the long side (the side the cut leans
    away from, measured from the section's bounds, so an asymmetric
    section works too). The body never reaches past 0 and L; the short
    point is the section's width across the tilt × tan(angle) shorter (a
    20 mm profile of 500 mm cut at 45°: 500 on the long side, 480 on the
    short one). The cuts only take material away; the frames stay those
    of the length itself.
  - The cut is made inside the feature, not as a cut feature of its own,
    so the cut list reads it from the definition.
  - `cut_back` (`{"a": <value>, "b": <value>}`): an inward
    end cap's thickness; the body stops that much short of the end, cut
    square (moved in from a miter's plane on a cut end), the length and
    the frames stay ([End caps](#end-caps)).
- **Names.**
  - The bodies are `<feature>.b<i>`, in the source's order.
  - A face of the source is `<feature>:part(<the source's face name>)`.
  - The end faces are always `<feature>:end_a` and `<feature>:end_b`,
    cut or not, so a sketch or hole on an end stays on it when its mitre
    changes.
  - The source's names do not change with its parameters (a profile's
    side faces are named after its section's curves). So sketches, holes
    and cuts on the part keep their place when the length or a mitre
    changes.
  - The face in `part(...)` is named in the source's own ids: they are no
    features of the design (references to `F7:part(F2:side(c1))` depend
    on F7 only, and copies leave the inner name as it is).
  - A square end's faces are the source's planar faces at z = 0 facing −z
    (z = L facing +z); the faces of the kernel's other names are kept.
- **Frames.**
  - Every `mount:<name>` joint origin of the source becomes a frame of
    the feature, `<feature>:mount(<name>)`, moved with the part's
    parameters (`end_b` follows the length).
  - A joint origin's `geometry` may name one: `{"mount":
    "F7:mount(slot_x+_1)"}` ([Kinds and frames](assemblies.md#kinds-and-frames)). Its
    origin and axes are then the frame's, not a face's middle.
- **Editing.**
  - The component can be activated and given features like any other
    component: a sketch on `F7:part(...)` and a hole, a cut.
  - Paste New copies the derived part with its own `parameters`. Move to
    Component, of its bodies and of its occurrence (another parent), keeps
    it.
  - Convert to Features (`convert_derived_part`) replaces it
    with its source's own features, every reference to it rewritten
    ([Convert to Features](linked-designs.md#convert-to-features)).
  - Results are cached by the source's digest, the row, the parameters'
    values and the ends; they are not kept in the result store (the
    source is evaluated again when the design opens).
- **Look and material**. A part whose library's
  `build` block names a `material` takes, on its bodies, the appearance
  its source's bodies all show (the end grain on its ends) and its
  library's material: the one the source's bodies all name, else the
  block's species or product with its density for the part's row (planed
  spruce 28 x 45 x 1800 mm is `Spruce`, 0.45 g/cm³, 1.02 kg). See
  [Materials](app-and-agents.md#materials), "A part placed from a library". A part
  without them gets them when the design opens.

### bound_length

```json
{"type": "bound_length", "parameter": "d12",
 "from": {"occurrence": "O3", "geometry": {"mount": "F5:mount(slot_y+_1)"},
          "shift": {"x": "d9", "y": 0, "z": 0}},
 "direction": "z",
 "to": {"occurrence": "O4", "geometry": {"body": "F8.b0", "face": "F8:part(...)"}},
 "mode": "face", "add": 0}
```

`BoundLength<n>` is a feature of the component that places both parts:
the BUILD commands make it in the parent of the two occurrences. It owns
`parameter`, a **reference parameter** (kind `reference`, like a driven
dimension's, [Values](core.md#values)). Its value is a length measured at the
feature's point of the timeline:

- The ray starts at `from`'s frame, an origin as for a joint, taken in
  the feature's component through the occurrences' placements there.
- The start is shifted along that frame's axes by `shift`, a set of
  values. BUILD writes there the parameters of the joint that slides the
  new part along a slot, so the ray follows the part when it is moved
  along the slot.
- The ray runs along the frame's `direction` (`z`, the default, `-z`,
  `x`, ...), or a vector `[x, y, z]` in the frame's coordinates (a part
  turned at an end).
- It ends on `to`, a planar face or a frame (the plane through its origin
  across its z axis). `mode` decides where:
  - `face`: the distance to the face;
  - `centre`: to the middle of the profile the face belongs to, half its
    section further;
  - `through`: to its far side;
  - `to_face`: to the plane of a face picked anywhere, not
    only one in the ray's way (*Length to a face* below); `to` may then
    also be an origin or construction plane; with `trim` the part's end is
    cut parallel to it ([Ends trimmed to a face](#ends-trimmed-to-a-face));
  - `to_origin`: to the origin of the frame, straight from the start wherever
    the frame is, without `direction`: a pipe laid between two ends ([Piping](#piping)).

  (The part is the body of the face, or of the derived part the frame is
  of; its far side is the farthest corner of its box along the ray.)
- `add` is added to the result: an overlap or a gap, and may be negative.

**Timeline order.** BUILD always puts the three features in this order:

1. the `bound_length`;
2. the derived part whose length the parameter sets;
3. the joint that places that part.

The ray never depends on the part it sizes. So moving the target
(dragging its joint), or moving the part along its slot, recomputes the
length.

**Failures and detaching.**

- A ray that meets nothing (its target behind the start or along the
  ray), a length of zero or less, or a target that is gone, fails the
  feature with the reason, and the reference keeps its last value.
- Two lengths bound to each other (each part's ray ends on the other)
  make a cycle, and the second one is refused when it is made. A length
  is bound only to a part placed before it in the timeline (its joint
  before the part's derived part): one placed later is refused too.
- **Detaching** (`build_edit` with a length value) replaces the reference
  with a dimension parameter of the same name, keeps its last value, and
  deletes the feature; the value given is then the length.
- A new bound length's `parameter` is given as a number, its first value:
  it becomes the feature's own reference parameter.

### Placement

**Where parts go.** BUILD needs no component to be
activated first. Its commands place parts in the **BUILD host**: the
active component when its policy takes components, else the nearest
component up from it (along its first path from the root) that takes
components and can be edited, as the design policy puts a new component
beside a part (*Design policy*). In a new design Component1
takes components (the general defaults), so the host is
Component1, the active component, and nothing is redirected; a component
set to `part` sends its parts up. When no component up takes
components, the active one (and the policy's refusal).
The `build_host` query names it. Every path (`at.occurrence`,
`length.bind.occurrence`) is from the host and every point and direction
(`at.point`, `at.direction`) in its coordinates; the joints and bound
lengths go into it. Bound lengths are assembly features, as joints are:
a component with the Assembly policy takes them. So no policy refusal
comes from where BUILD puts things.

A placed part is one component with one occurrence in the BUILD host.
With it come:

- its `derived_part`;
- the joint that places it;
- its `bound_length` features, when its length or size is bound.

The component records what BUILD made, in the design file too:

```json
"build": {"role": "profile", "source": "S1", "part": "F7", "joint": "F9",
          "bound": ["F6"], "added_by": null, "adds": [], "from": "b"}
```

- `added_by` is the connector component that added this one (a nut, a
  screw).
- `adds` lists the components and features a connector added (`"C5"`,
  `"F12"`): its fasteners, and the holes it machined into the profiles; a
  panel's clamps; a part's own end machining (`build_edit`'s
  `machining`).
- `junction` (a connector's only) is the `build_junctions` id it was
  placed at.
- `bound` lists the part's bound lengths (a panel has one per size).
- `from` (a part on a side or a rail) is the reference its
  joint's slide is bound to: `a`, `b` or `middle` (*Side placements*).
- `tilt` (a part on a side tilted along its target) is its
  tilt in radians, positive towards the target's end B (*Tilt*).
- `named_after` is the designation the component's name
  came from, while that name is automatic ([A part's automatic
  name](#a-parts-automatic-name)).
- `standard` is the standard its row is named by, with the region it was
  placed for ([The standard a part is named by](#the-standard-a-part-is-named-by)).
- BUILD reads these records. Other commands treat the component as any
  other, and a component without `build` is not a BUILD part.

**Joints BUILD makes.** Two frames that mate face each other: their z
axes are opposite, so every joint BUILD makes between two frames is
flipped (`flip: true`, `docs/libraries.md`, *Which way a frame's z
points*). Each is named `<part> on <target>` after the components it joins
([Drags and travel limits](#drags-and-travel-limits), *Joint names*).

- **A profile on another profile's side** gets a `slider` joint along the
  slot (`slide_axis` `x`, the slot's direction). The joint is between the
  new profile's `end_a` frame (`end_b` with `flip`) and the slot frame,
  flipped:
  - its `position.tx` is the distance of the new part's frame (its
    centre line, for a profile standing on the slot) from the target's
    end A along the slot, bound to the placement's reference `from`
    (kept in the component's record, *Side placements*
    below), so that the part keeps its place from it when the target's
    length changes:
    - from end A the offset is to the new part's **near face**:
      `tx` is the offset plus the part's reach behind its
      frame (half the section for a profile: offset 0 is flush with end
      A), a number (or the typed expression, shifted);
    - from end B the offset is to its far face (far from end A: its face
      nearer end B): `tx` is `L - offset - reach`, an expression of the
      target's length
      parameter (`d12 - 65` for offset 50 of a 30 profile);
    - from the middle the offset is of the new part's middle from the
      target's, positive towards end B: `tx` is `L / 2 + offset - middle`
      (`d12 / 2 + 15` for offset 30 of a 30 profile, `middle` the part's
      middle from its frame);
  - without an offset the click places it, and its reference and offset
    are stored as if typed (see *Side placements* below);
  - its `angle` is the rotation about the axis: 0, 90, 180 or 270°;
  - a drag does not move it: its slide changes only through Placement
    (`build_edit`), so a frame stays put ([Drags and travel
    limits](#drags-and-travel-limits)).
  - A part that is not a profile (a rail, a plate) mounts with its first
    frame of kind `slot`, `face` or `hole` the same way.
- **A profile on an end** gets a `rigid` joint between its `end_a` (or
  `end_b`) and the target's end frame, flipped. Its `angle` is the
  rotation. Straight, the new profile continues the target on its axis.
  Turned (a corner, *End placements* below), the target's frame has a
  `frame_override` whose z is the new direction (in the target's
  coordinates), whose x is the end frame's first axis not along it, and
  whose `shift` (along the turned frame's axes) aligns the corner; the
  shift moves with the end frame, so the corner follows the target's
  length. A bound length's ray starts at the shifted frame (its `shift`
  in the end frame's axes).
- **The first part,** on a plane, a point or a face, gets a `rigid` joint
  to that geometry, flipped, with a `frame_override` origin at `point`
  (anywhere on the plane, far from its origin too; without `point` at the
  geometry's own origin: the app's Enter on a chosen plane before the
  click that says where);
  without `at.geometry` it has no joint and is grounded at `at.point`
  (the origin when left out; the app's Enter without a pick), along the
  host's +Z. `at.direction` (the app's X, Y and Z buttons)
  turns it: grounded, its axis runs along it; on a plane or face the
  joint's `frame_override` turns the frame's z to it (its first axis that
  is not along it keeps the roll), so the part lies on an XY pick along
  X or Y from the click. The picked geometry may be the host's own (its
  origin planes, construction planes and faces) or any occurrence's
  under it, resolved through the occurrence path as joints resolve it.
  The override's origin and axes (the point, `at.direction`, the face's
  edge alignment and a lying part's lift) are kept in the plane's or the
  face's own frame (`frame_override.relative`), so that the
  part moves and turns with an origin plane, a construction plane or a
  planar face when it moves or turns at a recompute (an offset plane's
  distance edited, a body's height changed); on a planar face they are
  measured from the point of its plane nearest to the component's origin,
  so a face that grows in its plane leaves the part where it is, and only
  the face's movement along its normal (and a turn of its normal) moves
  it. On other geometry (a cylindrical face, an edge, a point) the
  override stays in the host's coordinates. On a plane or a planar face, an
  override in the host's coordinates (`frame_override.origin`, as a
  design may hold it) is read as it is
  and kept until the part's next placement edit
  (`build_edit`'s `at.offset`, `rotate` or `flip`), which writes the
  relative form at the same place; `build_preview`, `build_edit` and
  `build_parts`' `offset` read both.
- **A part that moves on another** (`linear.mate`: a carriage on its
  rail) gets the `mate`'s joint (`joint`, `axis`; slider by default)
  between its `mate.frame` and the target's first frame of kind
  `mate.on`, flipped, its slide at `at.offset` along x from `at.from`
  (end A, end B or the middle, as on a side but to the part's frame).
  Its slide gets travel `limits`, by default flush with the target's end A
  to flush with its end B, and it drags within them ([Drags and travel
  limits](#drags-and-travel-limits)).
  One whose `mate.on` is `slot` (a slider) placed on a profile's side (a
  side face or a slot frame as `at.geometry`) goes on that side as a
  profile does: `place` is `side`, the slot is the one of
  the face picked nearest `at.point`, its `mate.frame` slides on it at the
  click's snaps or `at.offset` from `at.from`. A cap gets a `rigid` joint between its first `end` (or `face`)
  frame and the picked end, flipped.
- **A connector** gets a `slider` joint between its first mate's frame and
  profile a's frame of the mate's kind (`to`) that faces the inner corner
  (the one turned most towards b), at the distance from a's meeting end
  that the second mate's frame lies from the first one's plane, turned
  about z so that its second arm lies towards b. Its fasteners (`nut`,
  `screw`, `washer`) get `rigid` joints, flipped, between their first
  `slot`, `hole` or `face` frame (their design's XY when they have none)
  and the connector's fastener frame.
- **A panel** gets a `rigid` joint (not flipped) between its design's XY
  frame and the picked profile's slot frame with a `frame_override` that
  puts the middle of the design's box at the panel's middle: its x along
  that profile, its z across the frame's plane. A panel design has its
  width along X, its height along Y and its thickness along Z (centred on
  its XY origin, or drawn from its corner and extruded from XY: its box
  says where it is).

### Commands

| Command | Fields | Result |
|---|---|---|
| `build_place` | `part` (`{"library", "url", "rev", "component", "config", "parameters"}`, or `{"source": "S1", "config", "parameters"}` to reuse a source, or `{"section": {"sketch", "region"}}`, a sketch's closed region as the section, [A sketch's region as a profile's section](#a-sketchs-region-as-a-profiles-section); `part.parameters`, {option: expression}, beside `part.config`: the command's own `parameters` win for a name in both, and the cut length is `length`'s; an option of a closed table in either chooses its row as `config` does, and values no row has together are refused), `at` (below: where it goes; `at.place` `parallel`: [Profiles in parallel](#profiles-in-parallel)), `rotate` (an angle: 0, 90, 180 or 270 deg on a part's side or end, any angle on a plane or a face; a number is radians), `flip` (true: the other end first), `length` (a value, or `{"bind": {"occurrence", "geometry"}, "mode": "face"/"centre"/"through", "add"}`, or to a picked face `{"mode": "to_face", "face": {"occurrence", "geometry"}, "offset"}`, [Length to a face](#length-to-a-face), or `{"match": "target"}` in parallel; left out: the source's default), `mitre` (`{"angle", "cut": "new"/"existing"/"shared"/"none"}`; left out: none on a square corner, `shared` on a corner at another angle at offset 0; every cut keeps the lengths as long points and a shared one makes the outer corners meet; *Mitres* below), `tilt` (on a side: an angle from -80 to 80 deg, positive towards the target's end B; *Tilt* below), `parameters` (other source parameters), `name`, `limits` (a part that slides on another, a carriage on its rail: `{"min", "max"}`, lengths from the target's end A to the part's frame, each left out or null for its default; refused for another part; [Drags and travel limits](#drags-and-travel-limits)), `to` and `lie` (a member by two points, [Members by two points](#members-by-two-points)), `along` (a member along an edge, [Members along an edge](#members-along-an-edge)), `lines` (a member along each sketch line, [Along sketch lines](#along-sketch-lines)), `spacing` (a set of members, with `spacing.fastener` and `spacing.fastener_count`: [Spacing sets](#spacing-sets), [BUILD: choosing and swapping fasteners](#build-choosing-and-swapping-fasteners)), `grade` (a member's own grade, [Lists](#lists)), `connection` and `both_ends` (how it is joined to the profile it meets, [Connections](#connections)) | `component`, `occurrence`, `name`, `features` (everything it added), `joint`, `bound`, `adds`, `warnings`, `part` and `mounts` (its derived part and that part's mount frames), `axis` and for a lying part `lifted` and `note` ([What a placing answers of the part](#what-a-placing-answers-of-the-part)), `place` (`side`, `end`, `frame`, `geometry`, `grounded`, `points`, `edge` or `lines`); a set adds `set`, `count` and `fasteners`, sketch lines `members`, `count` and `frame` ([A frame along sketch lines](#a-frame-along-sketch-lines)); undo step `Place <designation>` (a set's `Place <designation> x<count>`, sketch lines' `Place <part> along sketch lines: <n>`) |
| `build_edit` | `part` with `component` or `components` (placed profiles made from another part, [Another part for placed profiles](#another-part-for-placed-profiles)); or `component`, and any of `at.offset`, `at.from` (on a side or a rail: `a`, `b` or `middle`, on a side `gap`; an offset alone is from the part's reference, a `from` alone keeps the part where it is and recomputes its offset; on a plane or a face `at.offset` is off it along its normal as `build_place` takes it, a bound length's ray moving with it, and a `from` is refused), `at.across` (in parallel, [Profiles in parallel](#profiles-in-parallel)), `rotate` (quarter turns on a side or an end, any angle on a plane or a face), `flip` (true or false: which end meets; a slot connector: its legs swapped, [A connector's side and slot: Flip and Slot](#a-connectors-side-and-slot-flip-and-slot)), `slot` (a slot connector's slot, on its own with `flip`), `fasteners` (a connector's, on its own: [A connector's fasteners off and on](#a-connectors-fasteners-off-and-on)), `length` (a value detaches, a `bind` binds, `{"match": "target"}` in parallel), `ends` (`{"a": {"angle", "tilt"}, "b": ...}`; null squares an end; the length stays the long point), `tilt` (a part on a side: its tilt again, its ends recut; 0 squares it), `config`, `parameters` (an option of a closed table chooses its row as `config` does: the part's own values that go with the row it leaves are the new row's), `machining` (`[{"end": "a"/"b", "hole": {"diameter", "depth", "thread"}}]`: the part's own end machining, not a connector's; it replaces the whole list, an empty list takes it away), `shared_mitre` (`a` or `b`, on its own: the shared miter with the end this end meets, *Ends that meet* below), `limits` (a part that slides on another: its travel limits again, as `build_place` takes them, each left out or null for its default; an offset outside the limits is refused), `joint` (`{"end", "condition", "through"}`, on its own: the condition of the joint an end of a profile along a sketch line is in, [Joint conditions](#joint-conditions)), `to`, `at.point` and `lie` (a member by two points, placed anew from them, [Members by two points](#members-by-two-points)), `along` and `lie` (a member along an edge or a sketch line, [Members along an edge](#members-along-an-edge), [Along sketch lines](#along-sketch-lines)), `spacing` (a whole set laid out anew, [Spacing sets](#spacing-sets)), `frame` (a whole timber frame laid out anew, [BUILD: timber frames](#build-timber-frames)), `set`, `part` and `corners` (every member of a frame along sketch lines at once, `corners` every joint of it treated anew; another part for a member along a sketch line or an edge, [A frame along sketch lines](#a-frame-along-sketch-lines)), `connection` (with `set`: how every joint of such a frame is joined, null for none, [Connections](#connections)), `cuts` (`"refit"`: its joinery cut anew, [Joinery](#joinery)), `grade` (text; null clears), `grain` (a panel's: `width`, `height` or null, [Panels in the cut list and wood grain](#panels-in-the-cut-list-and-wood-grain)), `edge_banding` (a panel's, [A panel's grain in the view and edge banding](#a-panels-grain-in-the-view-and-edge-banding)) | `changed` (`offset`, `from`, `rotate`, `flip`, `slot`, `fasteners`, `detached`, `length`, `bound`, `tilt`, `ends`, `config`, `parameters`, `machining`, `limits`, `grain`, `along`, `lie`, `across`, `spacing`, `frame`; a shared miter: `ends`, `length`, `moved`; a joint's condition: `joint`, `along`, `ends`); a set's edit adds `set` and `count`, a frame's answers as `build_frame`, a frame along sketch lines' adds `frame` and, when its `corners` could not make a joint as asked, `warnings` ([A frame along sketch lines](#a-frame-along-sketch-lines)); undo step `Edit <name>`, a shared miter's `Shared miter of <name> and <name>`, a joint's `Joint of <name> and <name>: <condition>`; a part's automatic name follows its new designation in the same step ([A part's automatic name](#a-parts-automatic-name)) |
| `build_connect` | `junction` (an id from `build_junctions`), `part` (as `build_place`'s), `fasteners` (default true), `machining` (default true), `name`; a slot connector's `flip` and `slot` ([A connector's side and slot: Flip and Slot](#a-connectors-side-and-slot-flip-and-slot)); a wood fastener's `count` ([Wood fasteners](#wood-fasteners)); an outer connector's `side` and, for a post base instead of `junction`, `end` ([Brackets, hangers and post bases](#brackets-hangers-and-post-bases)); `joint` instead of `part` ([Joinery](#joinery)); `connection` instead of `part`, `junctions`, `replace` and `disconnect` ([Connections](#connections)) | `component`, `occurrence`, `part`, `mounts`, `adds`, `warnings` (a fastener that cannot be read is left out with a warning); fasteners that still touch each other: `clashes` ([Connector fasteners kept clear](#connector-fasteners-kept-clear)); with `slot` `each` also `members` and `count`; with `joint` `component` null, `features` and `cuts`; undo step `Connect <designation>` (joinery's `Connect <kind>`) |
| `build_panel` | `at` (`{"occurrence", "geometry", "point"}`: a face or a slot frame of one of the frame's profiles, *Panels* below; a member's face for a sheet), `part`, `thickness` (for a part whose thickness is a parameter), `parameters`, `name`, `faces` (a sheet's further faces, [Sheets on a face](#sheets-on-a-face)) | `component`, `occurrence`, `part`, `mounts`, `bound`, `fits` (false, with `reason`, when a fixed-width sheet is too narrow or too wide), `adds` (the clamps of a surface panel); undo step `Place <designation>` |
| `build_remove` | `component`, `set` (true: every member of its spacing set, timber frame or frame along sketch lines, [A frame along sketch lines](#a-frame-along-sketch-lines), with their fasteners) | `removed`: `components` (it and what it `adds`), `features` (its bound lengths, its holes in other parts, and what depends on them), `detached` (the bound lengths of other parts that end on it or start from it, detached first, so those parts keep their lengths) and `freed` (the parts placed on it, not grounded, that stay where they are, freed of it: their joint to it goes, they keep their pose as a part placed without a joint, their bound lengths to it become typed lengths as `detached` says); the joints of what goes, also those of a part joined to it from outside (a shaft through its hole), go, and what they placed stays where it is, with what is joined to it, a move of it on the timeline taken into account; `notices`: one information per freed part in words ("<part> stays where it was, no longer placed on <removed>.", its occurrence its place) and the cut-scope exclusions it dropped; the ends of profiles along sketch lines whose joints met a removed one's line are left square, one information each ([Joint conditions](#joint-conditions)); the cuts `with` it go out of the other members ([Joinery](#joinery)); an inward end cap removed alone gives its member its length back ([End caps](#end-caps)); undo step `Remove <name>`, which brings all back |
| `build_upgrade` | | `upgraded` (the connectors and fasteners placed again) and `count`: the slot connectors and their fasteners that the first placing rule placed (records without `rule: 2`), placed by the current one (*Where a connector goes* below), and the fasteners of the current rule held by a mount frame the wrong way round, set right; undo step `Place connectors by the current rule`, none when nothing changes. Then the fasteners of a connector of the current rule that sit on a face frame its source lists hole frames for go into the holes ([A connector's fasteners in its holes](#a-connectors-fasteners-in-its-holes); undo step `Put connectors' fasteners in their holes`). The application and `mitcad-cli` run it when they open a design; a refusal leaves the design as loaded, with a warning |

`at` says where the part goes: `{"occurrence", "geometry", "point",
"place", "offset", "from", "direction", "snap"}`.

- `occurrence` is a path from the BUILD host (uids or names).
- `geometry` is what was picked: a face or a frame of a placed part, or,
  for the first part, a plane, a point or a face. Without it the part is
  grounded at `point`.
- `point` is where it was picked, in the host's coordinates.
- `place` is `auto` (the default), `side` or `end`. With `auto`, the
  click decides:
  - a pick on a profile's end face (`<F>:end_a`, `<F>:end_b`) or end
    frame is `end`;
  - a pick on a side face is `side`: at the slot of that side nearest to
    `point` (of the slots on the face's plane when the kernel tells the
    face's plane; none there is a closed side), where `point` is along
    the profile (*Side placements*);
  - a slot frame is `side` at that slot; another frame (a rail's) is a
    mate.
- `from` is what `offset` is measured from on a side or a
  rail: `a` (the default), `b` or `middle`; on a side also `gap` (*Middle
  of Gap* below). It is accepted on an end and
  not used there.
- `offset` (a length: a number in mm or an expression) replaces the
  click on a side:
  - from `a`: the new part's near face from end A (0: flush with A);
  - from `b`: its far face (its face nearer end B) from end B (0: flush
    with B), positive towards A;
  - from `middle`: the new part's middle from the target's, positive
    towards end B (0: centred).

  On a turned end (a corner) it is the new part's end from the target's
  outer side (*End placements*); on a straight end it is not used. On a
  plane or a face it moves the first part off it along its
  normal, positive to the normal's side (out of a face), negative into
  it, whatever the direction: a standing part starts that far from it, a
  lying part is lifted off it. It is kept as the shift of the joint's
  origin b frame override, in that frame's axes, so it follows the face;
  the face's centre snap and its edge alignment stay. Grounded at a
  point it is not used.
- `direction`: on an end, the new part's axis in the host's coordinates
  (along the target: straight; or one of the four square to it, or any
  other); left out, a click on the end face decides (*End placements*).
  For the first part, the axis it runs along: grounded at `point`, +Z
  when left out; on a plane or a face, the frame's z when left out (a
  plane's normal, a planar face's outward normal: down from a face that
  faces down). A planar face of another body (not a BUILD
  part's) lines the part's sides up with the face's longest straight
  edge (its frame's x along that edge, unless the part runs along it;
  `rotate` turns it further), and without `point` the part starts at
  the face's centre of area (the app's Face normal sends neither
  `direction` nor `point`, so the part snaps there).
- `snap` (mm, optional): the app's least snap distance, about
  12 pixels at the click's depth. The model uses the larger of it and its
  own for the side snaps and the end face's zones, so that snapping works
  when the view is zoomed out and is never a one-pixel target.

**Side placements.** On a side the new part
never overhangs the target, a click snaps, and the placement is bound to
the reference the click resolved to:

- The part's reach along the slot is that of its box, turned as the joint
  turns it: a profile standing on the slot reaches half its section to
  either side of its centre line; its *width* along the slot is the
  whole section.
- A click centres the part on `point`'s distance along the profile, then
  (each distance at least `at.snap`):
  - within one section width of end A (its near face less than a width
    from the end, or past it) it goes flush with end A: from `a`,
    offset 0;
  - likewise flush with end B: from `b`, offset 0;
  - within a quarter width of the middle it is centred on the middle:
    from `middle`, offset 0;
  - within a quarter width of a place where it lines up with another
    profile of the frame it goes there (*In line with other profiles*
    below);
  - within a quarter width (at most a quarter of the grid, at most half
    of it with `at.snap`) of a grid point of the target's system
    (`system.grid`: its near face a whole number of grids from end A) it
    goes there;
  - at a grid point or between the snaps it is from the nearer end, its
    offset the distance of the new part's face from that end (to a
    thousandth of a millimetre).

  With `at.from` and no `at.offset`, the click's place is measured from
  that reference instead.
- The click's reference and offset are stored as a typed one would be:
  the joint's `position.tx` follows the target's length from end B and
  from the middle, and the component's record keeps `from`. So a part
  flush with end B stays flush with it, and one on the middle stays on
  it, when the target gets longer or shorter.
- Every placement on a side, a click's or a typed offset's, is kept
  within the target's length; one that would overhang goes flush with
  that end (from it, offset 0), a typed offset with a warning (`... flush
  with End B instead`). A part longer than the target stays flush with
  end A.
- `build_edit`'s `at.offset` and `at.from` are measured the same way: an
  offset alone is from the part's reference; a `from` alone keeps the part
  where it is and recomputes the offset from the new reference (its
  `changed` has `offset` and `from`).
- `build_preview`'s `side` gives `from` and `offset` as `at.from` and
  `at.offset` take them.

**Middle of Gap.** The profiles on a side split it into free stretches,
each from the far face of the profile towards end A (or end A) to the near
face of the one towards end B (or end B). They are:

- those standing on its slot (BUILD profiles whose slider joint is on that
  slot frame of that target);
- those that touch the side without standing on it: the member of a corner
  that takes up the side at either end, also the one the target itself is
  placed on (its end against the side), one lying across the side, and one
  whose far end meets the side while its joint is on another member. A
  profile touches when its box, cut by its end cuts, reaches the side's
  plane within 0.001 mm and stands on it within the new part's width across
  the side. One farther off that only lies in line with the side, one
  beside it and one past its end do not count, nor does one on another slot
  of the same side.

A part on the side can be centred in a free stretch and stay centred there:

- A click within a quarter width (at least `at.snap`) of the middle of a
  free stretch that a profile bounds and the new part fits in centres it
  there: `side.kind` `gap`, from `gap`, offset 0. The side's middle
  comes first where the two are the same place (a stretch without a
  profile is the whole side: its middle is the side's).
- `at.from` `gap`: `offset` is the new part's middle from the middle of
  the free stretch the click (`at.point`, needed) is in, positive towards
  end B; a click in no free stretch (on a profile) is refused (`there is
  no free stretch between profiles where the side was clicked`).
- The joint's `position.tx` is the middle of the bounding faces, an
  expression of the two profiles' slides: for 30 profiles (`d14`, `d20`
  their slides, each face 15 from its slide) `(d14 + d20) / 2` between
  two, `d20 / 2 - 7.5` from end A, `(d14 + d12) / 2 + 7.5` to end B
  (`d12` the target's length), less the new part's middle from its frame,
  plus the offset. A profile that only touches the side has no slide on it:
  its face is a number while it is at rest with the side's end A (`d20 / 2 +
  7.5` between a 30 member across end A and `d20`), else an expression of
  the slides, offsets and lengths of the joints between the two (the
  target's length for a member at its end B). So the part stays centred when
  either profile moves or the target's length changes. The component's
  record keeps `from` `gap` and `gap`, the two profiles (`[a, b]`, null for
  an end).
- When one of the two goes (`build_remove`, a delete, the joint its slide
  is in deleted), the part keeps its place and is bound to the end of the side nearer its
  frame: from end A its slide as a number, from end B the target's length
  less its distance from there (`d12 - 242.5`); its record's `from` is
  then `a` or `b` and its `gap` goes. Nothing is refused and the gone
  profile's slide parameter goes with it.
- `build_edit`'s `at.from` `gap` keeps the part in place, centred in the
  free stretch it stands in between the other profiles on its side (its
  offset the distance from that stretch's middle); a profile whose place
  follows the part's (one centred against it, one it carries) is left out,
  so no cycle is made. An offset alone on a part from `gap` is from the
  middle of the stretch it stands in. A wall's `from` (*timber frames*) is
  never `gap` (refused).
- A design saved before the profiles that only touch a side counted opens
  with its parts where they were: `build_parts`' `offset` is then how far
  such a part is from the middle of its free stretch as it is now (-25.4
  for one centred from end A instead of from a 50.8 member across it), and
  `build_edit` with `at.offset` 0 centres it.
- `build_preview`'s `snaps` have a `gap` at the middle of each free
  stretch a profile bounds and the part fits in (where no end or middle
  snap is); its `side` has `gap`: `{start, end, a, b}`, the free stretch
  the part stands in (from end A; null on a profile), whatever its
  reference, so that a change of From to Middle of Gap can keep it in
  place. `build_parts` gives `gap` (the record's, else null).

**In line with other profiles.** A part placed on a side
by a click also snaps where it lines up with the frame's other
profiles: a post a little beside the member crossing below goes in line
with it without measuring.

- The profiles are the BUILD host's profiles cut to length, but the
  target and those standing on the side's slot (one that only touches the
  side still gives its line-ups), whose
  axis is square to the slot and whose box has faces across it: a
  profile beside the target, above or below it, crossing it, or standing
  on another member (a brace at an angle has none).
- Each gives the places where the new part's near face is (from end A):
  - `inline`: its centre plane across the slot on that profile's;
  - `flush_face`: its face towards end A flush with that profile's face
    towards end A, or its face towards end B with that profile's face
    towards end B.

  Only places where the part stays on the side and fits in a free
  stretch (it stands on no profile of the slot) count; at one place
  `inline` comes first, then the profile made first.
- A click within a quarter width (at least `at.snap`) of one, after the
  ends, the middle and the middle of a gap and before a grid point, takes
  the nearest: `side.kind` `inline` or `flush_face`, `side.with` the
  profile. A grid point at the same place stays a grid snap. It is bound
  as a click between snaps is: from the nearer end, its offset the
  distance from it, so a typed `at.offset` overrides it.
- `build_preview`'s `snaps` have them, with `with`, where no end,
  middle, gap or grid snap is. A placing without `at.point`, a tilted
  part and a part on a side with no length have none.

**Across a side with several slots.** A side with two or
more slots (the long sides of a 30x60) has a frame of its own that no
library lists: its middle, `side_<side>` (`side_x+`), the side's first
slot frame (`slot_<side>_1`) with its origin halfway between the first
and the last slot frames' (by number; all of them in one plane, facing
one way). A profile standing on it is centred across the side: matching
sections have flush side faces and one centre plane.

- A click on a side (`at.geometry` a face, `at.point`) of a profile
  placed standing on its end (a part with `build.length`, role
  `profile`) takes the side's middle where the click is nearer its
  centre line than any slot's, else the nearest slot; with no
  `at.point`, or as near a slot as the middle, the slot. Other parts (a
  slider, a nut, a bracket) take the nearest slot.
- `at.geometry` may name it (`{"mount": "F7:mount(side_x+)"}`), as a slot
  frame. A part that does not stand on it with its end is refused (`...
  goes in a slot: only a profile stands centered between the slots of a
  side`).
- How it stands across is apart from the snaps along the side: the ends,
  the middle, a gap, a line-up and the grid snap as on a slot, and
  `at.offset` and `at.from` are measured the same way.
- The joint is a slider on that frame (`F7:mount(side_x+)`), resolved
  from the slot frames on every recompute, so the part stays centred when
  the host's section changes (another row or version) and keeps its place
  along the side when its length changes. A file saved with it opens
  with it.
- The profiles on a side's middle and those on its slots are in each
  other's way: each counts the others in its free stretches (*Middle of
  Gap*) and leaves them out of its line-ups.
- `tilt` and `build_edit`'s `at.offset`, `at.from` and `tilt` work on it
  as on a slot.
- `build_preview`'s `side.across` says how the part stands: `middle`
  (on the side's middle), `slot` (on a slot of a side that has a middle),
  null on a side with one slot. `build_parts` and the queries that list a
  part's frames do not list the middles; a placed part's joint names one.

**Tilt.** A profile on a side can lean along its host: a
brace. `tilt` (an angle, `build_place`, `build_preview`, `build_edit`;
0 or left out: square) leans it in the plane of the host's axis and the
side's normal, positive towards the host's end B, negative towards end A,
never across the slot. It is from -80° up to 80°; more is refused (`the
tilt is 85 degrees; it is from -80 up to 80`). Only a part on a side
tilts (a profile standing on the slot with an end); on an end its
direction turns it, and a tilted part takes no `mitre`.

- The foot (the end on the slot) is cut by the tilt's angle about the
  section axis across the slot, so it lies flat on the side; the cut
  keeps the length as its long point (*Ends* of the derived part), and
  the foot's long point stands on the slot's centre line.
- `at.offset` and `at.from` refer to the foot's long point on the slot:
  from `a` its distance from end A, from `b` from end B, from `middle`
  from the host's middle. A click and the snaps place the foot (its
  reach along the slot is the foot's, the section's width / cos(tilt)),
  and the foot stays within the host's length.
- The far end: with a bound length (`face`, `centre`, `through`) it is
  cut flush with the plane the length ends on (parallel to the face it
  meets), and the length is measured along the axis to that end's long
  point; with a typed length it stays square.
- The cuts are ordinary end cuts (`ends`): the cut list shows them and
  `build_edit`'s `ends` changes them. `build_edit`'s `tilt` sets the tilt
  again and cuts both ends anew (0: square, square ends); a turn, a flip
  or a new length of a tilted part keeps its tilt and recuts its ends.
- How it is made: the joint's side a (the part's end frame) has a
  `frame_override` that turns it and moves it to the foot's long point;
  the slot's frame and the slide (`position.tx`, the long point's place)
  stay as they are. A bound length's ray starts at the far end's long
  side in the foot's plane (`from.shift.x` the slide plus that shift)
  and runs along the part's axis (`direction`). The component's record
  keeps `tilt` (radians).

**End placements.** On a profile's end the new part
continues it straight or turns 90° at a corner:

- Without `at.direction`, a click on the end face (`at.point`) decides,
  in the target's own axes (those of its end frame, so a tilted profile
  turns as well):
  - in the inner half of the face both ways (at least `at.snap` across,
    as far as the face allows) the part continues straight;
  - in the band along an edge it turns 90° towards that edge (in a
    corner of the face, towards the nearer edge).

  A pick of an end frame, or without a point, continues straight.
- A corner is aligned: the new part lies in the target's plane (the plane
  of the two axes), centred on the target's section across the turn, and:
  - without a shared mitre it lies on the target's end face, its end
    flush with the target's outer side (the side away from the turn);
  - with a shared mitre the outer corners meet: the two
    overlap fully, the new part's outer side (away from the corner's
    inside) through the target's outer edge at its end and its end on
    that edge, and both are cut on the bisector of their axes through
    that shared outer corner, each at its long point. Both lengths are
    outer lengths: two 500 mm parts make a corner 500 × 500 mm outside,
    at 90° or any other angle;
  - `at.offset` moves the new part's end from the target's outer side
    along its axis, positive towards the turn (0: flush; negative: past
    the outer side).
- A corner's mitre left out: a square corner (90°, as the
  four `turns` are) has none, lying on the target's end face flush with
  its outer side; a corner at another angle is `shared` at offset 0 (by
  half the angle the corner has), none at another offset. `cut: "none"`
  places it without one, `cut: "shared"` mitres a square corner at 45°. A
  shared mitre at another offset is refused (`a shared miter needs
  offset 0: the outer corners meet only there`).
- A direction back along the target is refused.

**Mitres.**

- On an `end` placement, `cut` decides which ends are cut:
  - `existing` cuts the target's end by `angle` and leaves the new part
    square;
  - `shared` cuts both on the bisector, each by half the angle between
    their axes (45° each for two profiles at 90°; `angle` is not needed);
  - `new` cuts only the new part (the default `cut`);
  - `none` cuts nothing (a corner's default is `shared`, *End
    placements*).
- On a `side` placement only `new` is accepted.
- The cut's `tilt` comes from the two axes at the moment of placing and
  is stored in each part's `ends`: the target's end leans towards the new
  part's axis, the new part's end towards the target's. On a side the new
  part's end leans along the slot. Later rotations do not change it;
  `build_edit` does.
- Only cut-to-length parts have mitres.
- Every cut (`new`, `existing`, `shared`, the Ends command's and
  `build_edit`'s `ends`) keeps the part's length as its long point
  (*Ends* of the derived part): a mitred part never reaches past its
  length, and `build_cut_list`'s `length` is the length the body has on
  its long side.

**Ends that meet**. Two profiles placed apart (one on the
other's side near its end, a square corner on an end face, two parts
placed on planes) meet in a corner when an end of each touches,
overlaps or comes within 5 mm (`near`) of the other's section, their
axes at an angle and less than 0.5 mm apart across the corner's plane
(`build_end_meets`). `build_edit`'s `shared_mitre` (`a` or `b`) makes
there the shared miter a corner placement makes: both ends cut on the
bisector, each by half the angle between the axes and leaning towards the
other part, and each end moved to the outer corner, its length the long
point:

- a part's free end moves by its length;
- the end it is placed by moves by its joint's frame on the other side
  (`frame_override.shift`, along that frame's axes) and its length, so
  that its other end stays: a part on a side runs through to the other
  part's outer side;
- a grounded part's end A moves its occurrence and its length;
- a member along an edge or a sketch line (*Members along an edge*,
  *Along sketch lines*) moves its end by its edge frame's
  `start` (end A) or `end` (end B) offset, so that it still follows the
  edge or the line (`changed` lists `along`); two members along sketch
  lines of one component get the condition `mitre` kept with their joint
  instead (*Joint conditions*), their ends following the
  lines.

It is refused, in words, for a part tilted on a side, a part whose length
is bound or that is placed by two points or by a frame of its own, when
an end would move, and for a length outside the part's limits. One undo
step. A bound length refers only to parts placed before it, by design;
its refusal says so and how to miter the corner instead.

**Refusals.** The command changes nothing when:

- the part has no `build`;
- the role cannot go there (a panel, a connector or a fastener through
  `build_place`: they have `build_panel`, `build_connect` and their
  connector);
- the side has no slot frame (a closed side);
- the systems do not fit (a B-type slot 8 connector on an I-type slot 5
  profile), or the frame does not take the role (its `accepts`);
- the placement does not allow the mitre's `cut` (a shared mitre on a
  corner with an offset);
- an offset from end B or the middle on a part without a length;
- a direction on an end runs back along the target;
- a bound length would make a cycle, or ends on a part placed later;
- the length is outside the part's limits;
- the rotation is not a quarter turn.

### Queries

Frames in answers are `{"origin", "x_axis", "y_axis", "z_axis"}` in the
design's coordinates; lengths are numbers in mm and angles numbers in
radians, as joints have them.

| Query | Fields | Result |
|---|---|---|
| `build_preview` | `build_place`'s, `build_panel`'s or `build_connect`'s fields; a frame's with `frame` | what the command would do, without changing anything. A placing: `frame` (the new part's own axes at its end A, z running from A to B), `axis`, `lifted` and `note` ([What a placing answers of the part](#what-a-placing-answers-of-the-part)), `place` (`side`, `end`, `frame`, `geometry`, `grounded`, `points`, `edge`, `lines` or `parallel`, as `auto` decided), `length` (`value`: the length given, else what the part's ray gives in `mode`, else the source's default; `default`; `target`: what the ray meets first, `{occurrence, geometry}` with a frame of another BUILD part facing it, or the `bind` given, null when nothing; and `mode`), `ends` (`a`, `b`: `{angle, tilt}` or null; `target`: the target's end cut), `tilt` (radians), `snaps` (on a side: `{kind, offset, point}` for each place a click snaps to: `kind` `end_a`, `end_b`, `middle`, `gap`, `grid`, `inline` or `flush_face` (with `with`: `{component, occurrence, name}`, the profile it lines up with), `offset` the new part's near face from end A, `point` where its middle then stands on the slot, in the design), `side` (on a side: `{kind, from, offset, point, width, gap, with, across}`: the snap the click took (`end_a`, `end_b`, `middle`, `gap`, `grid`, `inline`, `flush_face`; `with` the profile of a line-up, else null), null between snaps, or `clamped` when the placement was kept within the target; the reference and the offset from it the click resolved to, or the typed ones, as `at.from` and `at.offset` take them; where the part stands; its width along the slot; `across`, how it stands across a side with several slots (`middle`, `slot`; null on a side with one slot); `foot`, where the part's frame meets the slot, a tilted part's foot long point, in the design; null elsewhere), `end` (on an end: `{zone, direction, turns, offset, mitre}`: `zone` `straight` or `edge` (what the click chose) or `given` (`at.direction`); `direction` the new part's axis in the host's coordinates; `turns` the four unit vectors square to the target in the host's coordinates, +x, +y, -x, -y of its end frame; `offset` a corner's offset, null when straight; `mitre` `{cut, angle}` the placement will use, the default resolved (`cut` `none`, `new`, `existing` or `shared`, `angle` in radians or null); null elsewhere), `closing` ([Frames of members](#frames-of-members)), `points` ([Members by two points](#members-by-two-points)), `spacing` ([Spacing sets](#spacing-sets)), `lines` ([Along sketch lines](#along-sketch-lines)), `parallel` ([Profiles in parallel](#profiles-in-parallel)), `host` (as `build_host` answers), `designation`, `warnings`. A panel: `frame`, `fits`, `reason`, `width`, `height`, `bound`. A connector: `frame`, `junction`, `fasteners` (`{frame, at}`), `fastener_parts`, `machining` (`{component, at, point, diameter, depth, thread}`), and a slot connector's `flip`, `flipped`, `flips`, `slot`, `slots`, `slot_frame`, `leans` and `frames` ([A connector's side and slot: Flip and Slot](#a-connectors-side-and-slot-flip-and-slot)); wood fasteners' `size` ([Wood fasteners](#wood-fasteners)); joinery's `cuts` ([Joinery](#joinery)). A frame: [BUILD: timber frames](#build-timber-frames), *Preview*. All: `body` (`"see analysis_shape"`) and `problems` (the refusal the command would give, then nothing else) |
| `build_parts` | | `parts`: for each BUILD component, `component`, `name`, `role`, `source`, `part`, `joint`, `designation`, `supplier`, `part_number`, `config`, `length`, `ends`, `bound` (`{feature, parameter, to: {occurrence, geometry}, mode, add}`, `add` the value in mm, a length to a face's offset; or null), `flip`, `rotate`, `tilt` (radians, 0 square), `machining` (its own, as `build_edit` takes it), `added_by`, `adds`, `junction`, `from` (a part on a side or a rail: `a`, `b`, `middle` or `gap`, else null), `gap` (from `gap`: the two profiles it is centred between, `[a, b]`, null for an end; else null), `offset` (a part on a side or a rail: its offset from `from` in mm, as `build_edit`'s `at.offset` takes it; a part that slides with no `from` recorded, a bearing on a shaft: from end A; a part on a plane or a face: its offset along the normal; else null), `from_ends` (a part whose `from` is set: `{a, b}`, where the axis of the part it is on meets its end A and its end B, in the design, `b` null when that has no length; else null), `ground` (true for a part on a plane or a face), `slides` (true for a part that slides on another by its joint, a carriage on its rail), `limits` (such a part on a part cut to length: `{min, max, default_min, default_max}` in mm from the target's end A to the part's frame, `min` and `max` the joint's, null when its joint has none; else null); and by what the part is: `along` ([Members along an edge](#members-along-an-edge), [Along sketch lines](#along-sketch-lines)), `parallel` ([Profiles in parallel](#profiles-in-parallel)), `kind`, `grade`, `set`, `spacing`, `cuts` and `board` ([Lists](#lists)), `seating` ([Wood fasteners](#wood-fasteners)), `frame`, `member`, `framing` and `frame_component` ([BUILD: timber frames](#build-timber-frames)), `frame_name` and `frame_kind` ([A frame along sketch lines](#a-frame-along-sketch-lines)), `end_cap`, `end_caps`, `cut_back` and `slotted` ([End caps](#end-caps)), `trims` ([Ends trimmed to a face](#ends-trimmed-to-a-face)), `grain` ([Panels in the cut list and wood grain](#panels-in-the-cut-list-and-wood-grain)), `edge_banding` ([A panel's grain in the view and edge banding](#a-panels-grain-in-the-view-and-edge-banding)), `section` (`{sketch, region}` for a profile whose section is a sketch's region, else null, [A sketch's region as a profile's section](#a-sketchs-region-as-a-profiles-section)) |
| `build_junctions` | `components` (optional: only the junctions of these) | `junctions`: `id` (`<a's component>:<a's at>\|<b's component>:<b's at>`, stable while the two parts and their meeting stay), `kind` (`L`, `T`, `cross`, `inline`), `a` and `b` (`component`, `occurrence`, `at` (`end_a`, `end_b`, the slot frame, or `side` on a closed side), `frame` (the part's own axes at its end A), `at_frame` (the `at` frame)), `angle` (between the axes), `systems` (`B8/30`), `space` (the free room in the inner corner: `{"x", "y", "z"}`: along a, along b to its farther end, across), `connectors` (components already there), `connection` (what connects them, or null) and `alike` ([Connections](#connections)), `wood` (two timber members, [Lists](#lists)); *How junctions are found* below |
| `build_end_meets` | `component` (optional: the ends it meets of this part only), `meets` (false: where the ends are only, none met; default true) | `ends`: each end of a profile cut to length: `component`, `occurrence`, `end` (`a`, `b`), `point` (where its axis ends), `out` (its axis out of the part), `leans` (`x`, `-x`, `y`, `-y`: where each tilt leans the cut's outward normal), `meets` (null, or the end it meets in a corner: `component`, `occurrence`, `end`, `angle` (each end's cut, half the corner), `lengthen` and `other_lengthen` (how far each end moves out for the outer corners to meet, negative in), `tilt` and `other_tilt` (the shared miter's, each leaning towards the other part), `away`, `across` (this end's other tilts: away from the other part, across the corner one way and the other), `problem` (why `shared_mitre` would be refused, in words, else null)), `why` (why it meets none, in words), `joint` (null, or the joint it is in: `kind` (`L` or `T`), `component` (the other profile), `end` (an L's other end, a T's null), `condition` (`mitre`, `butt`, `square`, `near_side`, `far_side`), `through` (a butt's profile that runs through, else null), `problem` (why the condition cannot be kept and changed, in words, else null), `warning` (stored member sections that are out of date, in words, else null); *Joint conditions*); `near` (the gap still taken, mm). *Ends that meet* |
| `build_cut_list` | `kerf` (optional, default 3 mm), `allowance`, `prices` and `welds` ([The cut list](#the-cut-list)) | `rows`, one per group of identical results (source, row, length, ends, machining and own features the same): `source`, `designation`, `supplier`, `part_number`, `config`, `length` (the part's length, its long point: the body's length on the long side of its angled ends), `ends` (`a`, `b`: `{angle, tilt}` or null), `machining` (`{at, diameter, depth, thread, connector}`: holes from connectors, and the part's own, `connector` null; a hole's `place` and `own`, [Connections](#connections)), `codes` (how the ends are ordered with their holes, [Connections](#connections)), `features` (how many own features the part has: holes, cuts), `quantity`, `mass` (each, kg; a section of a typed size: the value of its build block's `area_parameter`, the source's parameter of its area in the part's combination, times the density and the length), `components`, and for a section of a typed size, or a part of a source with text options ([Text options of a placed part](#text-options-of-a-placed-part)), `size` (its options' values but the length, `B 76.2, T 4.8`: its rows and stock apart from its source's other sizes). `stock`: per source and row (and typed size, whose `designation` is the source's name with its `size` in parentheses), cut from its longest stock length, `{"source", "designation", "stock_length", "pieces": [lengths in cutting order], "bars" (where each stock piece's cuts end in `pieces`), "needed", "offcut", "too_long"}`, longest pieces first into the first stock piece they fit (a kerf after each). `kerf`. `sheets` and `sheet_totals` (the panels), `plates` (end caps' plates), and with timber, profiled boards, `allowance`, `prices` or `welds` the fields of [The cut list](#the-cut-list). `other`: the parts list's rows of everything not in `rows`, `sheets` or `plates`. `left_out`: each profile or panel it cannot list, empty when it lists them all, `{component, reason}`, the reason in words ([The source of a Build part](#the-source-of-a-build-part)) |
| `build_host` | | the BUILD host (*Where parts go*): `component` (its uid), `name`, `path` (its first occurrence path from the root, uids joined by `/`, `""` for the root) and `active` (the active component); the app gives paths from it and points in its coordinates |

`analysis_shape` with `{"shape": "build_preview", ...}` and the same
fields gives the new part's bodies (a connector's, a panel's) in the
design's coordinates, as other analysis shapes, for the view to show
while a command is open. A profile's bodies are at the length the query
says (`length.value`): a bound length or none given is what the ray
meets, not the source's default. With `spacing` (a set, *Spacing sets*)
it gives every member's bodies, the last one ripped when the set rips it.

**How junctions are found.** From the derived parts' frames and boxes at
the marker: two profiles meet when their boxes touch or overlap within
the model's tolerance (0.001 mm). Then:

- an end on a side face (on a slot frame's plane, facing it, or on a
  closed side of the box) is `T`, or `L` when it is within the section's
  size of that side's end;
- two ends at one point are `L` (axes at an angle) or `inline` (on one
  axis);
- two sides crossing are `cross`.

`a` is the part whose end meets; of two ends, and of two sides, the
newer part.

**Cut ends**. A part whose metadata gives its section (a
timber member) has its material as its box on the inner side of its end
cuts, the planes its derived part cuts them by: an end on a side is in the
other part's material, not only its box; a cut end whose frame (on its
axis at the end, beyond the cut) is on no side meets a side with its cut
face's middle, the junction's frame there with z out of the cut (a
rafter's plumb cut on a ridge board: a `T`, `L` near the board's end);
two cut ends are a shared mitre only when their cut planes are one plane;
and two sides cross only where their materials meet: touching or
overlapping square to both axes and with an area in common across that
direction. So the two rafters of a pair, whose plumb cut ends stand on
the two sides of a ridge board and whose boxes overlap above it, are no
junction. A part of no such section is found by its box.

A connector fits a junction when its `junctions`, `systems` and `space`
match the junction. The list of fitting library parts comes from the
library side (`library_build_candidates` in [Library
commands](linked-designs.md#library-commands), given the junction), since the model knows
no library. `build_connect` refuses a connector whose `junctions` or
`systems` do not fit, or whose `envelope` is larger than the junction's
`space`.

**Where a connector goes**. Its first mate's frame slides
on profile `a`'s frame of the mate's kind that faces most into b (a
`slider` joint, flipped): at an L on b's side, towards b's farther end,
so that at every corner of a frame, the opposite and mirrored ones too,
the connector lies inside the frame. Along a slot its corner seats where
b's face towards a crosses that slot (a's end on b's side; at a shared
mitre b's inner face, half b's section further in), and its first mate
lies its distance from the second mate's face beyond that (`tx` an
expression of a's length when the end is a's end B). Its fasteners go
in its holes over slots, each entry's on its hole frames ([A connector's
fasteners in its holes](#a-connectors-fasteners-in-its-holes)), and get
`rigid` joints on their frames: a nut by its `slot` frame, **not
flipped** (the nut's frame and the connector's both point into the
profile, so the nut lies in the slot), a screw or a washer with its
shank into the profile and a `frame_override` `shift` that moves its
seat (a screw's head underside, a washer's face) back by the connector's
wall: the head bears on the wall's outer face, on a washer when there is
one. Held by its mount frame (an ISO screw's `shaft` frame
`seat`, z along the shank; a washer's `hole` frame, z out of its bearing
face; any mount frame's z points towards what the part goes on), it is
**not flipped** and the shift is along the frame's +z; a fastener without
mount frames is held by its design's origin (z out of the head), flipped,
and the shift is along its -z. The wall is measured on the
connector's own shape (`Kernel::segment_crossings`): segments along the
frame's -z, from half a millimetre in front of it, at eight points nine
tenths of the head's radius around the frame's origin (beside the hole),
the nearest exit of those that enter the material at the frame. A fastener whose library row the
design already holds as a source is taken from it without reading the
library. The records of such connectors and fasteners have `rule: 2`;
those without it are placed by the first rule (on a's side facing b's
own axis, a nut flipped, a screw's head on the profile's face), and
`build_upgrade` places them again: a connector only while it is where
the first rule put it (one moved along its slot stays), a fastener
only while its joint is as the first rule made it. It also sets right a
fastener of `rule: 2` held by a mount frame whose joint is flipped (its
shank out of the profile, its seat on the wall's far side): not flipped,
its shift's z negated, so
that its seat lies on the wall's outer face.

**Panels.** A panel in slots is placed from a picked inner face (or slot
frame) of a frame's profile: the slot there, the profile across the
frame whose slot faces it in the same plane, and those beside to the left
and right along the picked profile. Its height is the room across plus
twice the slot's depth less the clearance, its width the room between
the profiles beside likewise; bound lengths keep both so (from the
picked slot to the one across, from the left slot to the right). A size
that is no parameter of the panel (a sheet sold in widths) keeps its
value: it fits when it reaches into both slots and is no wider than
their depth less the clearance. A face with no profile across is refused
(`not inside a frame`). A surface panel (`mount: "surface"`) lies on the
picked outer face, its back on it. Where its width and height are
parameters it covers the frame around the face: across from the outer
side of the picked profile to that of the profile whose slot faces the
picked one's inner side, along between the outer sides of the profiles
beside (without them, the picked profile's length, with a warning);
bound lengths in `through` mode keep both so. Without a profile across it
keeps its size (a warning). Its clamps slide in the picked slot at the
panel's two ends, kept on the profile and inset by their own reach along
the slot (one in the middle when there is no room for two); they are its
`adds`, and `build_remove` takes them with it.

### The cut list

`build_cut_list` lists what BUILD placed as it is cut; its row in
[Queries](#queries) gives the fields of every answer. The fields below
for timber, profiled boards, rough sizes, costs and welds are added only
when the design has such parts or the query asks for them.

- **Timber.** With timber the answer adds `timber: true` and `totals`
  (`{running_metres, volume, mass}` over the timber rows), and every row
  adds `kind` (`timber` or null), `material` (`{species, finish, grade,
  density}`, the grade the part's own), `nominal` and `section`
  (`{width, height}`, mm; `nominal` adds `name`, the nominal size the
  member is sold by, when its part's `nominal` has one: lumber's `2x4`),
  `availability`, `running_metres` (length × quantity / 1000) and
  `volume` (m³, the section's area × length × quantity; the area W × T, a
  profiled board's `board.area`). A timber row's `mass` (each) is the
  density × the area × length.
- **Profiled boards** ([Profiled boards](#profiled-boards)): the answer
  adds `profiled: true` and `totals.area`, and every row `profile`,
  `cover` and `area` (null for other rows).
- Rows are grouped by the grade too, and `machining` lists the joinery
  cuts after the holes: `{at: null, kind, size, with, diameter: null}`.
- `stock` is per source and configuration row (`config` in the entry when
  the source has rows). A timber entry adds `stock_lengths`: each stock
  piece's length, the shortest of the source's stock lengths that holds
  its cuts (first fit of the longest pieces into the longest stock, then
  each piece shortened). `stock_length` stays the longest one offered, the
  packing limit. A timber entry's `offcut` is the sum over its stock
  pieces of the stock piece's length less its cuts, the kerfs between them
  and one more kerf where something is left, for the cut that separates
  the offcut: never below zero, and an exact fit needs no such cut. One
  1200 mm member from 2700 mm stock leaves 1494 mm at a 6 mm kerf.
- **Panels** are rows of `sheets`, with `sheet_totals`, not among `other`
  ([Panels in the cut list and wood grain](#panels-in-the-cut-list-and-wood-grain));
  **end caps' plates** rows of `plates`, not among `other`
  ([End caps](#end-caps)); a **timber frame's** members are grouped only
  with members of the same frame, each row naming its `frame`
  ([BUILD: timber frames](#build-timber-frames)).
- **Rough sizes** (`allowance`: `{"length", "width", "thickness"}`, mm,
  each zero or more, left out zero): what the rough stock of a wooden
  part adds to its finished size. A timber row adds `rough`: `{length,
  width, thickness}`, its length and section each with its allowance. A
  sheet adds `rough`: `{width, height, thickness}`, the length allowance
  along its grain (its `grain` side), the width allowance across it,
  starting from its `cut_width` and `cut_height`. Below zero: "the
  allowances must be zero or more".
- **Costs** (`prices`: `[{"source", "per", "price"}]`): a price per
  running metre (`per` `m`), square metre (`m2`) or cubic metre (`m3`) of
  a source's parts, or of every source's without `source`, in the
  design's currency (a plain number, zero or more; below zero: "a price
  must be zero or more"). Each row and sheet adds `cost`: by the first
  price of its source, else the first without a source, whose unit it has
  (a row has running metres, a profiled board's row its covered area, a
  timber row its volume; a sheet its area and volume), its quantity's
  amount times the price; null when no price fits. The answer adds
  `cost`, the sum of the rows' and sheets' costs.
- **Welds** (`"welds": true`): the answer carries the design's weld rows
  as `welds` beside its own ([solid-features.md](solid-features.md),
  *The `welds` query*).

```json
{"query": "build_cut_list", "allowance": {"length": 50, "width": 10, "thickness": 2},
 "prices": [{"per": "m2", "price": 10}, {"source": "S1", "per": "m3", "price": 450}, {"per": "m", "price": 3}]}
```

The parts library has MDF sheets (`mdf`, 3 to 30 mm, 1220 x 2440,
1220 x 2800 and 2070 x 2800 sheets; docs/libraries.md) beside its
plywood, OSB and chipboard.

Code: `core/model-build/src/cut_list.rs`, `core/model-build/src/wood_list.rs`,
`core/model-api/src/build.rs` (`CutListQuery`, `Allowance`, `Price`,
`row_cost`). Tests: `core/model-tests/build-timber/src/panel_joint_tests.rs`
(`the_cut_list_gives_rough_sizes_and_costs_when_asked`: the shelf's
sheets' rough sizes along and across their grain, their costs by the
area, the joists' rough sizes and costs by the running metre, the total,
the refusals), `cut_list_tests.rs`, `timber_tests.rs`.

### Classes

- `build_place`, `build_connect`, `build_panel` and `build_swap_fasteners`
  with `part.source` (a source already in the design) need no library and
  are class `model`, which the MCP server allows
  (`classes::command_class_with`, which looks at the fields).
  `build_place` with `part.section` (a sketch's region) is class `model`
  too, but not with a `spacing.fastener`, which is read from a library.
  `build_connect` with `joint` (no `part`) is class `model` too.
- With a library's part, `part.library` and `part.component` (`rev` and
  `config` optional; `rev` left out: the newest version installed), they
  and `build_edit` with `part` are class `model` as well: over MCP they run
  when that library is on this computer, by the rule and with the refusals
  of `insert_component` ([docs/mcp.md](../../../../docs/mcp.md), *Installed
  component libraries*), and never read the network. The `build_preview`
  query likewise.
- A `part` that names neither is class `remote` (as `update_library_parts`),
  and so is `build_frame`.
- `build_edit` is otherwise class `model`; with `frame` (a timber frame laid
  out again drives its fasteners from a library), with a `spacing.fastener`
  or with `fasteners` true it is class `remote`.
- `build_remove`, `build_upgrade`, `build_end_cap`, `build_trim`,
  `build_panel_joint`, `add_casework`, `set_body_grain` and the queries are
  class `model`.

### Length to a face

A length may end at a face the part does not run into:
the uprights of a split-level frame standing on bases at different
heights, each ending level with the first one's top.

```json
{"cmd": "build_place", "part": {"source": "S1"}, "at": {"point": [200, 0, 100]},
 "length": {"mode": "to_face",
            "face": {"occurrence": "O1", "geometry": {"body": "F2.b0", "face": "F2:end_b"}},
            "offset": 10}}
```

- `face` is what the length ends at, as `bind` names it: a planar face
  (a profile's end face too), a frame of a placed part, or an origin or
  construction plane of the BUILD host or of an occurrence under it.
- The part ends where its axis, from its start, meets that plane, wherever
  the face is: beside the part, above or below it. `offset` (a length,
  default 0) is added along the part, so 10 ends 10 mm past the plane and
  -10 short of it.
- It is a `bound_length` with `mode` `to_face`, its `to` the face and its
  `add` the offset: `{"bind": ..., "mode": "to_face", "add": ...}` says
  the same. The length stays bound: moving the part the face is of, or
  changing its length, moves this part's end with it.
- Refused, with the reason, when the plane runs along the part's axis
  (they never meet), when it is behind the part's start, or when the
  offset would end the part at or before its start. A face that is not
  planar is refused too; its place is painted.
- `build_edit` takes the same `length` (an offset left out is 0); the
  `build_parts` query names the mode `to_face` with the offset as `add`,
  and `build_preview`'s `length.target` is the face given.

### Along sketch lines

A frame from a sketch: draw the lines, pick a profile, get
one member per straight line, the corners mitered and butted.

```json
{"cmd": "build_place", "part": {"source": "S1"},
 "lines": {"occurrence": "",
           "curves": [{"sketch": "F1", "curve": "c5"}, {"sketch": "F1", "curve": "c6"}],
           "chain": false, "align": "center", "corners": "mitre"},
 "rotate": "90 deg", "flip": false}
```

- `curves` are sketch lines (`{"sketch", "curve"}`), curves of one sketch
  (`{"sketch", "curves"}`) or whole sketches (`{"sketch"}`: its lines that
  are no construction, no reference geometry and no axis), of a planar
  sketch or a 3D sketch; `occurrence` the path from the BUILD host to the
  component they are in (empty: the host's own). Another component's lines
  are taken where that occurrence shows them, inside a flexible one too, and
  the members follow them there, when that component's sketch changes and
  when the occurrence moves. All the lines are of that one component: a
  sketch of another one is refused, by `build_preview` in the same words as
  by `build_place` (`the line or edge is in another component than the place
  it was picked in`). `chain` adds the
  straight lines of the same sketches joined end to end to the picked
  ones, over and over. Each line is taken once.
- Each straight line gets one member of the part, cut to the line's
  length, placed **along the line** as a member along an edge whose edge is
  the line (*Members along an edge*, below; `along` with a sketch line
  and no `face` places one member so): an `edge_frame` on the line holds
  it, so moving or resizing the line moves and resizes its member on
  recompute.
- `align` is how each section sits on its line: `center` (the default),
  `above` or `below` (centred across the line, resting on the sketch's
  plane or hanging under it), or a corner: `left_above`, `right_above`,
  `left_below`, `right_below` (left and right looking along the line with
  the sketch's normal up; a 3D sketch's line has the host's Z square to it
  as up, its Y for a line along Z). `rotate` turns each member about its
  line in quarter turns; `flip` runs each one from its line's end to its
  start (the edge frame's `reversed`).
- **Corners** (`corners`: `mitre`, the default, `butt` or `none`; `true`
  and `false` read as `mitre` and `none`), in the same undo
  step, each joint's condition kept with it (*Joint conditions*, below):
  where two ends meet alone at a point, not in line (an L), `mitre` gives
  both the shared miter (*Ends that meet*: cut on the bisector, to the
  outer corner) and `butt` runs the member of the line picked first on to
  the outer corner and stops the other at its side (lines `chain` adds
  come after the picked ones, in the chain's order); where an end lies on
  another member's line between its ends (a T), it stops at that
  member's near side. Where three or more ends meet at one point, the
  member of the line picked first runs on to the outer corner (unless
  another end there continues its line) and the others stop at its side
  (one in line with it stays square); two of them that would still
  overlap are left square, named in `warnings`. `none` leaves every end
  square. Each joint changes afterwards with `build_edit`'s `joint`; an
  end to a face is Length's `to_face` (*Length to a face*). A corner that
  cannot be treated is left as it is, said in `warnings`.
- `existing` (default false) takes the profiles placed earlier along lines
  of the same sketch into the corners too ([Joining profiles placed
  earlier](#joining-profiles-placed-earlier)). Without it the corners are
  those of the lines picked together, and nothing placed before changes.
- Refused, in words and before anything is placed: an arc, a circle, an
  ellipse, a spline or a point among the curves (`members go along
  straight lines only`), a pick that is no sketch, a line with no length,
  and `at`, `to`, `length`, `spacing`, `mitre`, `tilt`, `along` and `lie`
  with `lines`.
- The answer is the first member's, with `members` (every member's
  component, in the lines' order) and `count`; `place` is `lines`. One
  undo step, `Place <part> along sketch lines: <n>`. The members are one
  frame: its own component, one folded timeline group, `frame` in the
  answer ([A frame along sketch lines](#a-frame-along-sketch-lines)).
- `build_preview` with `lines` answers the first member's preview with
  `lines`: `{"count", "frames", "lengths", "ends", "joints",
  "align_points"}` (each
  member's end A frame, length and end cuts (`{"a", "b"}`, each
  `{"angle", "tilt"}` or null, as `build_parts`' `ends`) as its joints
  make them once placed (the placing's own calculations, a
  miter's long points, a butt's member running through, a T's stem at the
  near side); `joints` each joint as
  `corners` treats it: `at`, `kind` (`L`, `T` or `three`), `condition`,
  `members` and `through`, the member that runs through, each an index in
  the lines' order, or null; `align_points` the points of the first
  member's section that `align` can put on its line, each `{"align",
  "at"}`: `at` is where that point is now, in the design, a little in from
  the member's end A, so placing with that `align` moves the section until
  the point is on the line); its shape (`analysis_shape`) is every
  member's, so cut.
- `build_parts` gives a member along a sketch line `along.line`:
  `{"align", "rotate", "flip"}`. `build_edit` takes `along.align`,
  `rotate` and `flip` for it (with `along`'s offsets and `config`), the
  joint's turn and shift worked out again; `lie` is refused for it. The
  joints it is in keep its section anew in the same undo step.

### Joint conditions

How profiles along sketch lines meet (code
`core/model-build/src/conditions.rs`), kept with each joint and changed
afterwards in one undo step for both members:

```json
{"cmd": "build_edit", "component": "C3", "joint": {"end": "b", "condition": "butt", "through": "C4"}}
```

- **An L** (two ends that meet, as *Ends that meet* finds them: touching,
  overlapping or within 5 mm): `mitre` (the shared miter: both cut on the
  bisector, each to the outer corner), `butt` (the member `through` runs
  on to the outer corner, square, the other stops square at its side;
  `through` is either member, left out the one that runs through there,
  else the one placed first) or `square` (both ends where their lines
  end, no cut).
- **A T** (an end whose axis crosses another member's axis between its
  ends, the end touching its side, into it or up to 5 mm short of it):
  `near_side` (to the side facing it), `far_side` (through to its other
  side) or `square` (where its line ends). Only this end changes.
- A condition that does not fit the joint's kind is refused in words, as
  is an end that meets nothing within 5 mm, and a joint of profiles that
  are not both along sketch lines of one component (use the shared miter
  or Length's `to_face` for them). `joint` goes on its own: `ends`,
  `length`, `at`, `rotate`, `flip`, `tilt` and `along` with it are
  refused. `changed` is `joint`, `along` and, for a miter, `ends`; undo
  step `Joint of <name> and <name>: <condition>`. A condition that would
  leave a member no length is refused.
- **Kept**: each end's condition is its edge frame's `start_meets` or
  `end_meets` (*edge_frame*, below): the other member's sketch line and
  both sections across their lines. The edge frame works the end out
  from the lines at every recompute, so an end follows when the member
  it meets moves with its line, and each member keeps following its own
  line (its edge frame's offset, not a detached length). A member edited
  with `build_edit` (any edit but `joint` and `shared_mitre`: `along`,
  `rotate`, `flip`, and a size swap by `config` or `parameters` among
  them) gets its sections kept anew in the joints it is in, the others'
  included, in the edit's undo step: a T's stem at the
  near side of a member swapped to a wider size stops at its new near
  side, and one undo takes both back. Editing the derived part with
  `edit_feature` also refreshes the stored sections in the same undo
  step, and so does an edit of the sketch a member's section is a region
  of (*A sketch's region as a profile's section*). If an edit elsewhere
  leaves a stored section out of date, `build_end_meets` describes it in
  `joint.warning`.
- **A miter follows its corner**: the edge
  frame measures `start_angle` or `end_angle` from both lines at every
  recompute. The derived part uses that angle and leans the cut towards
  the other member, including when it moves to the opposite side. Both
  ends cut on the new bisector and meet at the outer corner. Undo brings
  the old cuts back. An end cut set by hand in `build_edit`'s `ends`
  keeps its angle and tilt, and so does a miter whose cut is a stored
  angle rather than the edge frame's (as a design may hold it) until its
  condition is set again.
- **A member removed** (`build_remove`): the ends of the
  members left whose joints met its line, where no member is left along
  that line, become square (their joint and their cut go: as drawn), in
  the removal's undo step, with one information each in `notices`
  (`<name>'s End B is left square: <removed>, which it met, is removed.`).
  A joint that cannot be left square is said as a warning and kept; the
  member goes all the same. Following an ordinary deletion
  (`delete_feature`, `delete_occurrence`), the stored joint still puts its
  end at the line. `build_end_meets` reports the joint as stale in `why`
  when no member remains on that line. Undo restores the member and the
  joint's regular report.
- The joint refers to the other member's line, not to the member: no
  length binds to a part placed later, so neither the placing order nor
  the timeline's order of the members matters and nothing is reordered.
- `shared_mitre` on a member along a sketch line whose end meets another
  one's in an L sets the condition `mitre` (as `joint`).
- `build_end_meets` reports each end's `joint`: its kind, the other
  member, the condition (`mitre` for an end that has a cut but no kept
  condition, `square` for none), the member that runs through and a
  `warning` (above; else null). A deleted partner is reported in `why`.
  An end that keeps a joint with a remaining member reports that
  joint: the member along the line it meets, an L when that
  member keeps a joint with this end's line too, else a T; so a joint
  stays reported after its lines moved, also a sharp miter whose ends do
  not meet as *Ends that meet* finds them. An end that keeps none is
  found as *Ends that meet* finds it, and setting `mitre` works the cut
  out from both members' axes.

### Profiles in parallel

`build_place` with `at.place` `parallel` lays a profile (a part cut to
length) along a target profile: their length axes parallel, a long face of
the new profile against the outer plane of the target's side picked, so
that it rests across the slot opening. The side may be above, below or
beside the target: it is the one of the face picked (`at.geometry` a side
face of the target, `at.point` where on it) or of the side frame picked (a
slot frame, a member's face frame or a side's middle `side_x+`). An end
face is refused.

```json
{"cmd": "build_place", "part": {"source": "S2"},
 "at": {"occurrence": "O1", "geometry": {"body": "F3.b0", "face": "F3:part(F2:side(c2))"},
        "point": [3, 10, 120], "place": "parallel",
        "across": "middle", "from": "a", "offset": 0},
 "rotate": "0 deg"}
```

- **Across** (`at.across`): `middle` (the default) centres the new
  profile's section on the side: on the side's middle between two or more
  slots (*Across a side with several slots*), else on its only slot or
  face frame. `slot` puts the section's centre on one slot of the side:
  the slot frame picked, else the slot nearest `at.point` (the side's
  first slot without a point). Slots that do not lie in one plane have no
  middle: the slot picked then.
- **Rotate** (`rotate`, quarter turns) turns the new profile about its
  length axis; the face that then faces the target is the one in contact.
  Unturned it rests on its widest face (a section at least as wide along
  its X as along its Y on its −Y face, else on its −X face: a 20 x 40 on a
  40 mm face); 90 degrees on the next face (the 20 mm one of a 20 x 40).
  Any other angle is refused.
- **Length**: left out, or `{"match": "target"}`, the new part's length is
  the target's own length parameter (its derived part's length slot uses
  that parameter), so it follows the target's length; a value is a typed
  length. A bound length is refused.
- **From and Offset** (`at.from`, `at.offset`) place it along the target
  as a part on a side is placed (*Side placements*): from `a` (the
  default) its end A from the target's end A, from `b` its end B from the
  target's end B (positive towards A), from `middle` its middle from the
  target's (positive towards B); `gap` is refused. Offset 0 when left out:
  with the target's length both ends are flush. Unlike a side placement it
  may overhang the target's ends (a 600 mm profile from end A at offset 0
  on a 400 mm target: flush with end A, 200 mm past end B).
- `flip`, `tilt`, `mitre` and a bound length are refused; the systems need
  not fit (the profile is in no slot).

**What it makes.** A `slider` joint along the target's frame (slide axis
`x`, along the target), flipped, between the new part's `end_a` frame with
a `frame_override` and the target's frame. The override puts the frame on
the contact face: its origin on the face, centred on the section, at end A;
its z out of the face; its x along the part. The joint's `angle` is 0 (the
override takes the turn). Its `position.tx` is bound to `from` as a side
placement's (an expression of the target's length parameter from end B and
the middle; with the target's length, the offset itself, negated from end
B). So the profile follows the target when the target moves or turns, and
when its length changes: a matched length with it, a typed one keeping its
place from its reference. The component's record has `from` and `parallel:
true`; the file keeps both, so the reference and the offset are there when
the design is opened again.

**Preview.** `build_preview`'s `place` is `parallel`; `side` is as on a
side (`from`, `offset`, `point`, `width` the part's length, `across`:
`middle`, `slot`, or null on a side with one frame), `snaps` is empty, and
`parallel` has `target` (component), `occurrence`, `frame` (the target's
frame it lies on), `across`, `rotate` (radians), `length` (`match` or
`typed`) and `normal` (the side's outward normal, in the design).
`length.value` is the target's length or the typed one.

**build_parts.** A part placed so has `parallel`: `{target, frame, across,
rotate, length}` (`length` `match` or `typed`), and its `rotate` is that
turn (its joint does not turn); `from` and `offset` are as a part on a
side has them. Null for any other part.

**Editing.** `build_edit` of such a part takes `at.offset`, `at.from` (a
new From alone keeps it where it is), `at.across` (`middle`, `slot`),
`rotate` (quarter turns), `length` (a value, or `{"match": "target"}`),
`config` and `parameters`: the part is placed anew on the same side with
what changed (its joint and its derived part edited), in one undo step
(`Edit <name>`; `changed` lists `offset`, `from`, `across`, `rotate`,
`length`, `config`, `parameters`). `flip`, `tilt`, `to`, `lie`,
`at.point` and a bound length are refused; `ends`, `machining`, `cuts`,
`grade` and `limits` go in a `build_edit` of their own (as for any part).
`at.across` and `{"match": "target"}` on a part that is not placed in
parallel are refused.

A matched length shares the target's parameter: a typed length detaches
it (a parameter of its own), and binding the target's length later (Build
› Length) leaves the profile at the length it had.

Code: `core/model-build/src/parallel.rs` (`plan_parallel`,
`contact_override`, `parallel_of`, `ParallelCrateOps::edit_parallel`),
`place.rs` (`PlaceKind::Parallel`, `LengthInput::Match`), the record's
`parallel` in `core/model/src/build/mod.rs`, `core/model-api/src/build.rs`
(the preview's `parallel`, `build_parts`' `parallel`). Tests:
`core/model-tests/build-frames/src/parallel_tests.rs` (a 20 x 40 on a
400 mm 20 x 20 crossmember: matched and typed lengths, the three
references, above, below and beside, Rotate, a side with two slots
centred and on a slot, the target moved, turned and longer, a reopened
file, `build_edit`, refusals, side and end placements beside them). The
application: app/COMMANDS.md, BUILD, *Parallel*.

### Drags and travel limits

A frame BUILD placed stays put when something is dragged, follows its
parameters and Placement's edits, and a carriage slides on its rail
within limits.

**Drags leave placed parts at their Offset.** The joint BUILD places a
part with (on a side, an end, a plane or a face; a connector's and its
fasteners') keeps its driven values under a drag: its Offset, From and
Rotate change only through Placement (`build_edit`).

- `joint_drag` and `drag_occurrence` solve those joints with each driven
  motion held at its value (its limits pinned there for the drag), so a
  drag of anything else moves no part of the frame, and a drag past a
  carriage's limit does not push its rail along its slot.
- A drag of a part BUILD joined (any but a carriage), or of a frame's
  grounded first part, is refused in words that say to use Placement:
  `Arm:1 stays where it was placed: move it with Placement`. A part freed
  of a removed part (no joint, not grounded) drags as any
  other.
- The `joints` query's degrees-of-freedom units and `joint_dof` carry the
  refusal as `held` (the application's drag hint shows it before a drag
  starts).
- Nothing is grounded to hold a frame: a Placement edit of a lower profile
  moves it and every part placed on it, and a length change of a target
  keeps a part placed from its end B at its offset from there.

**Travel limits for a carriage.** A part placed by its `linear.mate` (a
carriage on its rail, a slider in a slot) whose joint slides along a part
cut to length gets `limits` on its slide (`limits.tx`). A part whose slide
is along its target frame's z (a bearing on a shaft: a slider along z, or
a cylindrical joint) gets them the same way on that slide (`limits.tz`,
from the shaft's end A along the shaft):

- by default from where it is flush with the target's end A (its frame
  its reach behind the frame from end A, a number) to where it is flush
  with end B (an expression of the target's length parameter, `d12 - 20`
  for a carriage 40 long about its frame), so that they follow the
  target's length;
- `build_place`'s and `build_edit`'s `limits` (`{"min", "max"}`, lengths
  from end A to the part's frame, each left out or null for its default)
  set them; `limits` for a part that does not slide on another is refused
  (`… does not slide along another part: it has no travel limits`), Min
  greater than Max too;
- its slide stays draggable (the one exception to the rule above), within
  them: a drag past a limit stops it there; two carriages joined by a
  Rigid joint or a Rigid Group drag and move together ([Carriages that
  move together](#carriages-that-move-together));
- a placement offset outside them is refused in words (`the offset puts
  Carriage beyond its travel on Rail: it goes between Min and Max of its
  travel limits`); a click past them puts the part at the nearer one; a
  `build_edit` of the limits that leaves the part outside them is refused;
- a turn (`build_edit`'s `rotate`) takes the new reach's default for each
  limit that was its default.

`build_parts` gives such a part `slides` and `limits` (`min`, `max` and
the defaults, in mm); BUILD's Placement shows them as Min and Max (empty
while a limit is its default), and Linear Component offers them for a
carriage.

**Joint names.** A joint BUILD makes is named `<part> on <target>`, after
the components on its two sides (`MGN12H on MGN12 L400`; a connector's
after the connector and profile a; a part on the host's own geometry after
the host). It follows their names (the automatic ones, [A part's
automatic name](#a-parts-automatic-name), and a rename) in the step that
changes them, while the joint has the name BUILD gave it; a joint renamed
by the user keeps its name. Names need not be unique (feature names are
not). A joint named `Joint<n>` keeps that name.

Code: `core/model/src/build/held.rs` (which joints a drag holds, the
refusal), `core/model/src/joints.rs` (`drag`), `core/model-build/src/travel.rs`
(the limits), `core/model/src/build/auto_name.rs`
(`DocState::follow_build_joint_names`, called from `Document::apply`).
Tests: `core/model-tests/build-frames/src/drag_travel_tests.rs` (a
bearing's along z:
`bearings_on_a_shaft_have_travel_limits_and_a_coupled_drag_stops_at_the_first`
in `carriages_together_tests.rs`), and the UI test
`tools/ui-scripts/build-drag-travel.mitcad-ui`.

### Carriages that move together

Two carriages BUILD placed (parts placed by their `linear.mate` whose
joint slides: carriages on a rail, bearings on a shaft; on one rail or
on two) and joined by a Rigid joint, or by a Rigid Group, move as one.

- **Who follows.** The carriage of the Rigid joint's side `b` follows the
  carriage of side `a`; in a Rigid Group every carriage after the first
  follows the first. A carriage follows one other (the first Rigid joint
  or group in the timeline that joins it); a join that would make
  carriages follow each other round a loop is left out. Only the
  carriages' own joints that come before the Rigid joint or group, in
  its component, count; a suppressed one joins nothing.
- **Recompute.** From the Rigid joint's or group's point of the timeline
  the follower's slide (its joint's driven motions) is free within its
  travel limits, so the Rigid joint solves by moving it (it does not
  fail as `neither side can move`). Before that point the follower stays
  at its own offset. A Rigid joint that does not hold so (the follower
  cannot reach within its limits) fails with the solver's words and
  releases nothing.
- **Stored offset.** The follower's offset (its joint's `position`,
  BUILD's Placement Offset) is rewritten from where it is after each
  command (in that command's undo step), so `build_parts` and Placement
  show where it is: a Rigid joint at offset 0 that moves it onto the
  other carriage gives it that carriage's offset. A bearing on a shaft
  (its slide along the shaft frame's z) has no `from` recorded; its
  offset is from end A, in `build_parts` as in `build_edit`; it has
  travel limits along the shaft as a carriage has along its rail
  ([Drags and travel limits](#drags-and-travel-limits)).
- **An offset that is an expression** keeps it. Where the
  offset is a user parameter (the Offset typed as its name), a plain
  number that nothing else uses (no other feature, parameter, binding,
  configuration or CAM item, and no other value of the joint), the
  parameter takes the new offset and the joint keeps naming it. Any other
  expression refuses the move (a drag, an edit of the other carriage, a
  Rigid joint that would move it) in words, and the expression stays: an
  offset by formula, `Carriage 15:2 cannot move with Carriage 15:1: its
  offset is by formula (base + 150 mm), calculated from its expression;
  make its offset a number, or a user parameter only it uses`, a parameter
  by formula (`its offset is the parameter p, which is by formula (…)`),
  one something else uses (`… the parameter shared, which is used by
  twice as well`), one that is not a user parameter, or one whose limits keep it
  from the new offset. A command that does not move the follower (it
  stays where it was before the command) leaves its expression as it is.
  BUILD's own form of an Offset typed as a number from End B or the
  middle (`d12 - 140`, `d12 / 2 + 15`: only the target's length named)
  is no user's formula: its number changes and the form stays, so the
  follower stays measured from there and follows the rail's length.
- **Moves.** An edit that changes the offset of one carriage of such a
  set (`build_edit`'s `at`, a drag, `drive_joint`, a parameter) moves the
  others with it: their offsets become where the joints put them with
  that carriage at its new offset, solved from where the occurrences
  are. An offset that would take another carriage beyond its travel
  limits is refused: `the offset puts Carriage 15:2 beyond its travel:
  it moves with Carriage 15:1`. A drag of either carriage moves both and
  stops both where the first of them reaches a limit. An edit that
  changes the offsets of two carriages of one set is taken as it is.
- A driven slide that does not follow (a slider with a position that is
  no carriage BUILD placed, or a carriage joined to something else) still
  holds its side, and a joint whose sides cannot move says so in words:
  `Plate:1 is held at its driven position by Joint1 on Base:1, which
  cannot move` (*What recompute does*).

Code: `core/model/src/build/follow.rs` (who follows, the stored offsets,
the moves), `core/model/src/joints.rs` (`release_followers`,
`coupled_values`, `held_side`), `Document::apply` (`document.rs`).
Tests: `core/model-tests/build-frames/src/carriages_together_tests.rs`
(with
`bearings_on_a_shaft_have_travel_limits_and_a_coupled_drag_stops_at_the_first`,
`a_follower_s_offset_as_a_user_parameter_keeps_the_parameter`,
`a_follower_placed_from_end_b_stays_measured_from_there` and
`a_follower_s_offset_by_formula_refuses_the_move_in_words`) and
`a_joint_says_what_holds_its_sides` in
`core/model-tests/joints/src/joint_tests.rs`.

### A part's automatic name

A placed BUILD part is named after its designation (`Profile 30x30 B8
L=1000`, the library's pattern with the part's values; a second part of
the same designation `… L=1000 (1)`, as a free component name). The name
follows the designation while it is automatic:

- **Automatic** is a name equal to the designation it came from, or that
  with the ` (k)` suffix a free name adds. The record keeps that
  designation (`named_after`, set at placement and at each automatic
  rename); in a design saved without it, a name equal to the part's
  designation before the change (or with the suffix) counts as automatic.
  A name given at placement (`build_place`'s `name`), or set later
  (`rename_component`), is the user's and never changes.
- **When:** every command whose step changes what a part's designation is
  made of: a typed length (`build_edit`'s `length`, Derived Component's
  Length, Press Pull's Edit Instead on its free end), a bound length that
  follows its face (the face's part edited), an along-edge member's edge or
  offsets (or the face it lies on moving), a length formula's parameters
  (`set_parameter`), a row or the options (`build_edit`'s `config`,
  `parameters`). The part takes the new designation, made unique among the
  components (when two parts trade designations in one step, each takes
  the plain name the other leaves).
- **Where:** inside the command's own step, after its recompute (a bound
  length's measured value counts) and before its undo step is kept: one
  Undo restores the length and the name, and the step keeps its label. A
  recompute without a command (opening a design) renames nothing; a part
  the step made, or renamed itself (Swap Fastener, which keeps its own
  rule), keeps the name the step gave it.
- Only parts whose source, row or values changed in the step are checked,
  so an edit of a large frame configures no other source.
- Renaming does not change the length: a value would detach a bound
  length, and a name that is not the library's pattern says nothing.
  Length and Derived Component change it.
- A library part (not BUILD) keeps its own rule (its options, row or
  version changed, `set_component_parameters`, `update_links`), with the
  same comparison: its old designation, or that with ` (k)`.

**Press Pull on a part's end.** The `face_run` query (*Press Pull
continued*) gives a cut-to-length BUILD part's free end a `feature_end`:
`{"uid": <its derived_part>, "name": <the component's name>, "type":
"derived_part", "input": "length"}`. The free end is the one its length
moves: not the end it is placed from (its joint's own frame, `end_b` for a
flipped part, else `end_a`), and neither end while its length is bound (to
a face, or along an edge). Press Pull then offers **Edit <part> Instead**,
which opens Derived Component at its Length; OK sends `build_edit` with
`length`, so the cut length, the cut list and the name follow.

Code: `core/model/src/build/auto_name.rs`
(`DocState::follow_build_designations`, called from `Document::apply`;
`is_automatic_name`), `core/model-api/src/press_pull.rs`
(`build_part_end`). Tests: `core/model-tests/build-frames/src/auto_name_tests.rs`
(a typed length and its undo, a suffixed name, a user's name, a bound
length, a formula, a row, a design without `named_after`, the `face_run` ends),
`core/model-tests/build-timber/src/edge_tests.rs` (an along-edge member's
offsets), and the UI test `tools/ui-scripts/derived-part-edit.mitcad-ui`
(Press Pull on a profile's free end, Linux, Windows and macOS).

#### The standard a part is named by

A size can have a standard of several regions (`ISO 4014` and `JIS B 1180`;
the rows' `standards`, [docs/libraries.md](../../../../docs/libraries.md#standards-and-suppliers-of-rows)).
`standards_region` says by which of them a new part is named:

```json
{"cmd": "build_place", "at": {"point": [0, 0, 0]}, "length": 600,
 "part": {"library": "mitcad-parts", "component": "hss-rect-a500", "config": "4x2x3/16",
          "standards_region": "japan"}}
```

- It is `international`, `europe`, `north_america`, `japan`, `korea`, `china`
  or `india`, in every `part` of a Build command (a frame's and a spacing
  set's too), in a `connection`, and in `build_mount`, `build_mount_preview`
  and `build_mount_edit` themselves, for the mount's hardware.
- The part is named by the first of its row's standards that is of the region.
  Left out, and where the row has none of the region, the row's first standard
  names it, as before.
- What the part brings is named by the same region: a connector's nuts and
  screws, a frame's fasteners, a panel's clamps. Piping has a standard of its
  own (`build_piping`).
- The name is kept with the placed component, in its Build record:
  `"standard": {"name": "JIS B 1180", "region": "japan"}`, without `name`
  where the row had none. `designation` in `build_parts`, the component's
  name, `parts_list` (`designation`, `library.standard`) and `build_cut_list`
  follow it, on any computer. Parts of one size named by two standards are two
  rows of the cut list. A design without the field shows what it did.
- A part placed already keeps its own as long as it is of the same component,
  whatever region is given: with `build_edit`, `build_swap_fasteners`, a
  frame's or a set's edit and `build_mount_edit`. In a row that has not the
  kept standard it takes the first of the kept region. Made from another
  component, it takes the region given. `replace_component` with
  `library.standard` names a profile by that standard.

Code: `core/model/src/standards_region.rs` (`ChosenStandard`,
`LibraryRow::standard_by`), `core/model/src/build/part_info.rs`
(`chosen_standard`, `designation`), `core/model-build/src/place.rs`
(`keep_region`), `mount.rs` (`keep_names`). Tests:
`standards_region_7938_tests` (`core/model-tests/build-frames`), and in the
application `tools/ui-tube-picker-test.sh`.

### A connector's fasteners in its holes

A slot connector's face frames (`mount_a`, `mount_b`, a plate's
`mount`) say where it seats; its fasteners go into its holes. Each
`connector.fasteners[]` entry names its face (`frame`) and lists that
face's **hole frames** in `frames`: frames of kind `hole` at each through
hole's centre on the face, z as the face frame's (into the profile), x
along an elongated hole, with the hole's `diameter` and an elongated
hole's `length` (docs/libraries.md, "Connectors").

- `build_connect` (and `build_preview`, whose `fasteners` list
  `{frame, at}` per hole) puts the entry's nut, screw and washer in each
  of its hole frames that lies **over a slot**: on the face of a slot
  frame of any profile in the BUILD host (within 0.5 mm), facing it,
  within half the slot's opening (`build.slot.opening`, else the
  system's slot width) of its centre line and along the profile's body.
  Every slot of the side counts, not only the one the connector mates
  with, so holes across a 40 or 80 mm side and a plate's hole over the
  other profile get theirs. The nut is turned a quarter about the hole's
  z when the hole's x runs across that slot. A hole over no slot (over an
  end, a closed side, a mounting plate's holes for a device) stays
  empty, without a warning. An entry without hole frames, or whose
  design has none of them (with a warning), puts its hardware on the
  face frame.
- **Centred on a side.** On a side with two or more slots a connector
  whose hole frames lie over more slots when it stands on the side's
  middle (`side_x+`) than on the slot it was planned on
  stands on the middle (its joint's frame), moved across by as much: a
  bracket as wide as a 60 mm side, its holes over both slots.
- `build_upgrade`'s last step: a connector of the current rule whose
  fasteners sit on a face frame that its source lists hole frames for
  (one in the middle of the face) gets them in the holes as
  `build_connect` puts them; the old ones are removed, the connector
  stays where it is and its record's `adds` lists the new ones. Undo step
  `Put connectors' fasteners in their holes`; `upgraded` lists the
  connectors and their new fasteners. A second upgrade changes nothing.
- `library check`: a slot connector's `frames` name frames of kind
  `hole` the part lists (without a timber fastener's `count` and `on`); a
  fastener entry of a face on a slot without hole frames is a warning.
  With the geometry kernel (the application's and `mitcad-cli`'s
  `library_check`) each hole frame must lie on a hole of the design,
  within 0.5 mm of its centre: from points on the frame's axis behind
  its face, rays along its x and y meet the hole's walls; where the hole
  is narrowest (the bore, not a recess around it) the middle between
  them is the centre.

Code: `core/model-build/src/connect.rs` (`host_slots`, `over_slot`,
`fastener_holes`, `fastener_pieces`, `centred_on_side`, `unholed`,
`fill_holes`), `core/model-commands/src/build/hole_frames.rs` (`hole_fit`,
`hole_frame_problems`), `core/ffi/src/libraries.rs`
(`hole_frame_errors`), `core/vcs/src/library/build.rs`
(`check_connector`), `tools/libraries/connector_holes.py`. Tests:
`core/model-tests/build-frames/src/connector_holes_tests.rs`,
`core/vcs/src/tests/library_build.rs`
(`slot_connectors_name_the_hole_frames_of_their_faces`).

### A connector's side and slot: Flip and Slot

A slot connector whose two legs go to the same kind of frame (a bracket's
`mount_a` and `mount_b` both to a slot) can sit at a junction two ways
round, its first leg on either profile; one whose body is not the same
either way (a bracket with a side wall on one edge) looks different each
way. Its default does not depend on which profile was placed first
(the junction's profile a is the newer one at coincident ends), and the
user chooses the other way and the slot.

`build_connect` takes two fields for it (a timber junction's and a
joint's ignore them):

- `flip` (bool, default false): the connector's legs swapped between the
  two profiles: its second mate on profile a's slot, its first on b. A
  connector without a second leg to the same kind of frame refuses it:
  "… does not flip: it has no second leg that goes where its first does".
- `slot`: on a side of profile a with two or more slots, which one: a
  number from 1 (by the slot frames' numbers, `slot_x+_10` after
  `slot_x+_9`, never by their names' order), or `"each"`: one connector
  on each slot of the side, in one command and one undo step (the answer's
  `component` the first, `members` all of them and `count`). A number the
  side does not have refuses: "there is no slot 3 on that side of …: slots
  on it: 2".

The default, the same whichever profile was placed first:

1. **The slot:** the first across the side, the canonical way: the side's
   slots ordered along their frames' y axis turned towards +Z, else +Y,
   else +X (a component of 1e-6 or less counts as none); ties go to the
   lower number.
2. **The side:** the connector placed both ways, its body's centre (by
   volume where the kernel measures it, else its box's centre) compared:
   where the centres differ across the slot by more than 0.001 mm, the
   way that puts the centre towards the middle of profile a's side when
   it has two or more slots (two brackets on its two slots mirror each
   other), else towards the canonical direction across the side; where
   they differ only otherwise (legs of different lengths), the connector's
   first mate on the profile whose axis is nearer level (the smaller |z|
   of its axis, then the smaller |y|); a connector the same either way
   keeps its first mate on profile a.
3. **Centred on the side** (*A connector's fasteners in its
   holes*): with the default slot only, the connector stands on the
   middle of a side with two or more slots instead when more of its hole
   frames lie over slots there; a slot the user chose is kept.

`flip` is relative to that default: `flip: true` is always the other way.

`build_edit` of a placed slot connector takes `flip` (bool) and `slot` (a
number, 1 up) on their own (other fields refuse: "a connector's Flip and
Slot are edited on their own: send the other fields in another
build_edit"): the connector is planned again at its junction with them, a
field left out keeping the record's, its joint moved to the new slot and
mate, its holes placed again where it has them, and the fasteners it
brought placed anew in its holes over slots where it then stands (as
`build_connect` places them). One undo step; the answer's `changed` names `flip` and `slot`.
`slot` on a part that is no connector refuses ("… is no connector: Slot is
a connector's"), on a connector not placed at a junction too.

The record keeps them (`connector_flip`, written only when true;
`connector_slot`, the number chosen, written only when one was), so a save
and reopen and `build_upgrade` leave the connector where it is.
`build_parts` gives a connector's `flip` from its record (another part's:
its `end_b` first), so `build_edit` with the opposite turns it and turns it
back.

`build_preview` of a connector (the `build_connect` fields with
`"query": "build_preview"`) answers, beside a connector's other fields:

- `flip`: as asked; `flipped`: whether it is placed with its legs swapped
  (the default's way and `flip` together); `flips`: whether it can flip;
- `slot` (the number it goes on, of the first with `each`), `slots` (how
  many slots that side has), `slot_frame` (that slot frame's name);
- `leans`: the direction across the slot (a unit vector in the design's
  coordinates) its body leans to as placed, the edge its side wall takes;
  null for a connector the same either way;
- `frames`: the frame of each connector placed (two with `each` on a side
  of two slots), whose bodies the preview shape shows.

```json
{"cmd": "build_connect", "junction": "J3", "part": {"library": "…", "component": "bracket20x40-i5"}, "slot": 2, "flip": true}
{"cmd": "build_edit", "component": "C12", "flip": false}
```

Code: `core/model-build/src/connect.rs` (`SlotChoice`, `plan_connects`,
`plan_connect_by`, `edit_connector`, `make_connector`),
`core/model-build/src/place.rs` (`EditInput::slot`),
`core/model/src/build/mod.rs` (`BuildRecord::connector_flip`,
`connector_slot`), `core/model-api/src/build.rs` (the preview's fields).
Test: `core/model-tests/build-frames/src/connector_side_slot_tests.rs`
(a bracket with a side wall at an L of coincident ends and at a butt in
both orders; Flip, Flip again and undo, and `build_parts`' `flip` with
each; Slot 1, Slot 2 and Each on a side of two slots; eleven slots by
number; an edited connector through a save, a reopen and `build_upgrade`;
a nut that stays on its connector's frame when it flips; a bracket's nuts
and screws in its holes over the slots, placed anew when Flip and Slot
move it, and back with an undo).

### End caps

An **end cap** (the app's End Cap, `app/COMMANDS.md`)
closes the open end of a profile cut to length (a steel tube, a bar, a
slot profile) with a plate made of the member's section. Each cap is a
BUILD part of its own: a component named `<member> End Cap` (role
`end_cap`, no library source) whose body is an `end_cap` feature, joined
to the member's end frame (`end_a`, `end_b`) by a rigid joint, flipped,
so that it follows the member when it moves, its section when its size
or row changes and its end when its length changes.

```json
{"cmd": "build_end_cap",
 "ends": [{"component": "C3", "end": "a"}, {"component": "C3", "end": "b"}],
 "thickness": "5 mm", "inset": "1 mm", "chamfer": "6 mm", "direction": "inward"}
```

| Field | Meaning |
|---|---|
| `ends` | The ends to cap: a BUILD part (uid or name) and its end, `a` or `b`. An end picked twice is capped once; an end cap named instead stands for its member's end |
| `thickness` | The plate's thickness, greater than 0 |
| `inset` | How far the plate is set in from the outside of the section (left out: flush) |
| `ratio` | Or the inset as a share of the thickness (`0.2` of 5 mm: 1 mm); not with `inset` |
| `chamfer` | The plate's corners chamfered by this much, at least the corners' round; left out or 0: none |
| `direction` | `outward` (the default): the plate past the end; `inward`: the member cut back by the thickness and the plate in its place |

The answer lists the `caps`: `component`, `occurrence`, `member`, `end`,
`name`, `designation` and `new` (false for an end that had a cap: the
cap there is changed, not doubled), and their `count`; one undo step,
`End Cap <member>` (`End Caps x<n>` for several).

**The plate.** Its outline is the member's outer section as the geometry
gives it, read from the member's end face (`<F>:end_a`, `<F>:end_b`)
across the end frame's z. The face's
boundary falls into loops; the one that encloses the most is its
**outer loop**, the others are its holes. The section is **closed** when

- its outer loop is convex (it never turns inward), whatever holes the
  face has: a tube or a bar of a convex shape (square, rectangular,
  round, oval, elliptical, hexagonal, octagonal, or a convex section
  sketched by the user); or
- the face has exactly **one hole and it is the inside of a wall**: a
  hollow section of any outline, such as an L-, T- or star-shaped tube
  or a tube with a notch. The wall is the face's area over the mean of
  the two loops' lengths (exactly the wall of a tube whose inside is its
  outside offset); every point of the outer loop lies between 0.4 and
  2.5 walls from the hole, and every point of the hole as far from the
  outer loop. A tube's corners stay inside that band (a sharp outer
  corner lies 1.41 walls from a sharp inner one), a slot profile's
  corners lie much further from its core bore.

Why not by convexity alone, or by the face alone: a solid section whose
outline turns inward is, by its geometry, an angle, a channel or a beam
(a solid L bar and an angle have the same end face), so the geometry
cannot call it closed; a hole that is no wall's inside is a slot
profile's core bore, and several holes are a slot profile's chambers.
A hollow wall round one hole is what only a tube has.

- A **closed section** gets its outer loop. The inset offsets the loop
  inwards with the sketch offset's construction: its lines and arcs
  exactly (a corner round shrinks by the inset and a round smaller than
  the inset leaves a sharp corner; a corner that turns inward gets a
  round of the inset's radius about it), an ellipse or a spline as a
  spline within the sketch offset's tolerance. An inset that would split
  the outline into parts (across a waist narrower than twice the inset)
  or make a part of it vanish is refused in words, as is one that leaves
  nothing. A round tube or bar makes a disc.
- An **open section** (an angle, a channel, a beam, a slot profile, a
  solid section whose outline turns inward) gets the rectangle round the
  section with the round of each of its corners, a circular edge whose
  centre lies its radius in from both sides of the corner. The inset
  shrinks the rectangle on every side and the rounds by as much.

A chamfer cuts each corner of the outline that points outward:

- a corner between two straight sides rounded by an arc tangent to both,
  its legs the chamfer long from where the sides meet (45 degrees on a
  right-angled corner); the chamfer must be at least as long as a round
  reaches along the sides (its radius on a right-angled corner);
- every sharp corner, where the outline's curves meet with a tangent
  break: between two straight sides, a straight side and a curve (an
  arc, an ellipse's arc, a spline), or two curves. Its legs reach the
  chamfer's length from the corner in a straight line (on a curve, the
  chord from the corner); the curve keeps the rest of itself.

A corner that points inward (an L's inner corner) is left as it is: a
chamfer there would add to the plate. A chamfer that leaves nothing of a
side between two corners is refused. A section whose outline has no
corner (round, oval, elliptical: its curves run on into each other)
refuses a chamfer in words. The size the lists give (`Plate 40 x 40 x
5`, `width` and `height`) is that of the rectangle round the plate (a
hexagon's across its corners and across its flats), the `area` the
outline's own.

**Inward.** The member's derived part gets a `cut_back` at that end
(`{"a": <value>, "b": <value>}`, [derived_part](#derived_part)): its body
stops that much short of z = 0 or L, cut square, the end faces still
`<F>:end_a` and `<F>:end_b`; its length, frames and joints stay. The
cap's thickness is that parameter (an expression of it), so the two are
one value. The cut list lists the member that much shorter.

**Refusals, in words.** A part that is no profile cut to length; an end
that is mitered (an end cap goes on a square end: square it with Ends
first; `build_edit`'s `ends` and `shared_mitre` refuse to miter an end
that has a cap); an end another BUILD part is placed on (a library cap,
a profile on its end); an inset that leaves nothing of the section, or
that splits a closed section's outline into parts; a chamfer less than
the corners' round, or one that leaves nothing of a straight or curved
side; a chamfer of a section without corners (round, oval, elliptical);
an inward cap as long as the member.

**Removing.** A member's record lists its caps among what it `adds`: they
go with it (`build_remove`). A cap removed alone gives an inward cap's
member its length back.

**The `end_cap` feature.**

```json
{"type": "end_cap", "member": "F7", "end": "b", "thickness": "d30",
 "inset": 1, "chamfer": 6, "direction": "inward"}
```

`EndCap<n>`: the plate of a BUILD profile's derived part (`member`, in
another component, before it in the timeline) at `end`, in that end
frame's coordinates (x and y across the member, z out of the end; an
outward plate from z = 0 to the thickness, an inward one from minus the
thickness to 0). Its body is `<F>.b0`, faces `<F>:side(…)`,
`<F>:start(…)` and `<F>:end(…)` as an extrusion's, its frame
`<F>:mount(seat)` (z towards the member) the one the joint mates. The
feature fails, in words, on a mitered end and on the refusals above
when its values change.

The same feature on a **planar end face** of a body of its own component
(`"face": {"body": "F4.b0", "face": "F4:end(…)"}` instead of `member` and
`end`; the `.solidcraft` import's frame members' end caps): the plate
lies on the face, z its outward normal, x along the face's longest
straight edge, the section the face's boundary: its outer loop for a
closed section, else the box of the boundary with its arcs' rounds, as
above; it is a new body of the component, and an inward cap cuts the
member's body back by the section's box.

**Queries.**

- `build_end_caps` lists the design's end `caps`: `component`,
  `feature`, `member`, `end`, `direction`, `thickness`, `inset`, `ratio`,
  `chamfer`, `designation`. With `ends` and a `thickness` (and the other
  fields of `build_end_cap`) it also previews them without changing the
  design: `plates` (`component` and `end` of each member's end, `cap`:
  the cap there already or null, `outline`: the plate's points round its
  start face in the design's coordinates, arcs in short lines; `along`:
  the vector across its thickness; `size`, `thickness`, `area`, `disc`)
  and `problems` (`component`, `problem`: each refusal in words, with the
  member it is about).
- `build_parts` gives a cap its `end_cap` (as `build_end_caps`' entries)
  and its plate as its `designation`, every part its `end_caps`
  (`{"a", "b"}`: the cap component or null), its `cut_back` (`{"a",
  "b"}`, mm or null) and `slotted` (a profile with slots, whose library's
  caps of its system come first).
- `build_cut_list` lists the plates apart, in `plates`: `designation`
  (`Plate 40 x 40 x 5`, a disc's `Plate D46.3 x 5`), `width`, `height`,
  `thickness`, `area` (mm²), `disc`, `material` (the members' species, if
  any), `quantity`, `mass` (each, kg, by the members' density),
  `components` and `members`; the caps are not among its `other` parts.
  The parts list (`parts_list`) gives each cap that designation, and the
  cap's body takes its member's material and look.

Code: `core/model/src/features/end_cap.rs`, `core/model-build/src/end_cap.rs`;
tests `core/model-tests/build-frames/src/end_cap_tests.rs`, the UI test
`tools/ui-build-end-cap-test.sh`.

## BUILD: timber construction

Timber members, wood fasteners, brackets and hangers, joinery and sheets
use the commands of *BUILD: profile assemblies* above, extended here.
Everything said there holds; the slot path (profiles with `slot` frames,
their connectors, nuts and panels) needs no field below, and none
changes what it does. The app's Timber
tool (`app/COMMANDS.md`, *Timber*) and its Profile tool drive the same
commands; the Profile picker lists no timber. Code: `core/model/src/build/meta.rs`,
`core/model-build/src/` (`place.rs`, `timber.rs`, `spacing.rs`, `wood.rs`,
`joinery.rs`, `cut_list.rs`, `edge.rs`); tests `core/model-tests/build-timber/src/timber_tests.rs`,
`edge_tests.rs`.

### Library metadata the model reads

The library's format is in [docs/libraries.md](../../../../docs/libraries.md#build-components)
(*Timber*). The model reads these fields of a source's `build` block,
leniently (unknown fields are ignored, a value is a number in mm, kg,
kg/m³ or % or a text with its unit):

- **Rows.** `build.rows` is `{"<configuration row>": {a partial build
  block}}`. For a part made in a row, the row's block is deep-merged over
  the component's: objects merge key by key, other values (numbers, texts,
  arrays) replace. The component's own fields are the default row's. Every
  read below is of the merged block of the part's row (`config`, or the
  source's default row when left out).
- **A timber member**: `role: "profile"`, `kind: "timber"`. `section`
  `{width, height}` is the actual size: the section lies on XY centred at
  the origin, `width` (W) along X and `height` (T, the thickness) along Y;
  `L` runs along +Z. `nominal` `{width, height}` is the nominal size (at
  20 % moisture), with an optional `name`, the nominal size it is sold by
  (`2x4`), which the cut list carries. `material` `{species, finish, grade, density, moisture,
  product}`: `species` `spruce`, `pine`, ...; `finish` `sawn`, `planed` or
  `dimensioned`; `grade` (`""` or `C24`, ...) the default grade;
  `density` kg/m³; `moisture` %. `availability` `standard` or
  `less common`. `tolerance` is carried, not used. `length` as a
  profile's (`parameter` `L`, `min`, `max`, `stock` the stock lengths,
  `default`). `frames`: `end_a`, `end_b` (kind `end`) and four `face`
  frames `face_xp`, `face_xn`, `face_yp`, `face_yn` at z = 0 on the side's
  centre line, z out of the side, x along +Z (as slot frames). No
  `system`, no slot frames, no `mass_per_metre`: the mass is the density
  times the volume (W × T × the length).
- **A wood fastener**: `role: "fastener"`, `wood` `{kind: "screw" |
  "nail", diameter, length, head}` (the row's sizes, through `rows`), and
  an `axis` frame (kind `shaft`): on the axis at the head's bearing
  surface, z along the shank towards the tip (the tip at z = length).
- **A bracket, joist hanger or post base**: `role: "connector"`,
  `connector.placement: "outer"`, `connector.fit` `{kind: "angle" |
  "hanger" | "post_base", section: [a, b], width: [min, max]}`,
  `connector.mates` whose first frame (`{"frame": "mount", "to": "face"}`)
  places it (*Brackets, hangers and post bases* below), and
  `connector.fasteners`: `[{"frames": [hole frames], "count": n, "on": "a"
  | "b", "screw" | "nail": {library reference, with its row}}]`. A hole
  frame (kind `hole`) lies on the connector's surface the head bears on,
  z out of it towards the head (facing the screw's `axis` frame). `on` is
  the member the fasteners are driven into (`a` the one whose end meets).
- **A sheet**: `role: "panel"`, `panel.mount: "face"`, `panel.thickness`
  (a value or its parameter), `panel.width` and `panel.height` (the
  parameters that size it), `panel.stock` (`[[w, h], ...]`, the sheet
  sizes sold, mm), `material` `{product, density}`; thicknesses as rows.
  The design's width runs along X, its height along Y and its thickness
  along +Z, as other panels.

A part is **timber** when its merged block's `kind` is `timber`; a design
**has timber** when one of its BUILD parts is. A placed part whose block
names a `material` (timber, sheets, their brackets and screws) takes its
source's body appearance and material, when the source's bodies that set
one set the same (a document appearance of the source is copied in); slot
profiles keep their look. A cut-to-length part whose source gives the caps
of its extrusion (`<F>:start(...)`, `<F>:end(...)`, its faces at z = 0 and
L) one face appearance (`set_face_appearance`; the timber's end grain)
shows it on its end faces, `<F>:end_a` and `<F>:end_b`, square
or cut at an angle.

### Face sides

A `face` frame of a member (`role: "profile"`) is a side as a slot frame
is: `build_place` (and `build_preview`, `build_edit`, `build_junctions`,
bound lengths) treat it as one, with these differences:

- `at.geometry` may be a face frame (`{"mount": "F7:mount(face_yp)"}`) or
  a side face of the member with `at.point`: the face frame of that side
  (the one on the face's plane when the kernel tells it, else the nearest
  to `at.point`). A side with a slot frame takes the slot; a
  face frame is taken only where a side has no slot frame.
- The new part sits anywhere along the side: no grid snaps (a member has
  no system); the end and middle snaps, `at.offset` and `at.from` (`a`,
  `b`, `middle`), keeping within the length, `rotate`, `flip`, `tilt`,
  `mitre` (`new`), bound lengths (`face`, `centre`, `through`), corners
  and shared mitres on an end work as for profiles.
- Across the side the new part stands centred on the side's centre line.
- No systems are checked between members (a part without `systems` fits
  any); a slot connector or nut is refused on a member (`a member has no
  slots`).
- A bound length's ray meets a member's face frames as it meets a
  profile's slot frames.

### Members by two points

`build_place` takes `to` and `lie`:

```json
{"cmd": "build_place", "part": {"source": "S1", "config": "48x148"},
 "at": {"occurrence": "", "geometry": "xy", "point": [0, 0, 0]},
 "to": {"point": [3000, 0, 0]}, "lie": "edge"}
```

- `at.point` is the start and `to.point` the end, both in the BUILD
  host's coordinates. The member runs from start to end (end A at the
  start, unless `flip`). Without `length` its length is the distance; a
  `length` (a value or a `bind`) replaces it.
- `at.geometry` (optional) is what the member lies on: a plane (`"xy"`),
  a planar face, or a face frame or side face of a member (with `at.occurrence`).
  The member lies on that plane: its axis is lifted off it by half the
  section across it, and it is held to it by a `rigid` joint whose
  `frame_override` gives the start and the axes (so it follows a member
  it lies on). Without `at.geometry` it is grounded, its axis through the
  two points.
- `lie` turns it about its axis: `flat` (the default), the section's
  smaller dimension across the plane it lies on (without a plane: along
  the host's +Z, its "up"); `edge`, the larger one. On a plane the side
  that faces it lies on it. A member standing square to the plane (a
  post) stands centred on the start, its X along the host's X. `rotate`
  (quarter turns) turns it further.
- **A point and a direction** (the app's Timber tool: a click, then a
  typed or auto length): with `length`, `to.point` gives only
  the direction. A value runs the member that long from the start; a
  `bind` (`mode` `face`, `centre`, `through`, `add`) binds it to what the
  ray from its start along the direction meets, as on a side: its
  `bound_length` starts at the plane it lies on (the host's origin when
  grounded), shifted to the start, so the length follows the target.
- The answer's `place` is `points`. `build_preview` answers as for any
  placing (`frame`, `length`, `box`). Without `length` its `length.value`
  is the points' distance (as placed), and `length.target` names what the
  ray from the start towards `to.point` meets first, the target an auto
  length binds to (null when nothing is in the way).
- `build_edit` of a member by two points takes `to` (`{"point"}`), `at`
  (`{"point"}`) and `lie` again: it is placed anew from them (the same
  component, derived part and junctions).
- **Between members**: without `length` (and without
  `spacing`), an end whose point is inside another member cut to length
  (a timber member or a profile; its box), while the other point is not
  on that member, is cut back to where the member's axis meets that
  member's face: a square butt there, so that a member clicked between two
  studs (on their centre lines, as the app's snaps give them) fits between
  them, not into them. A free member (no `at.geometry`: its axis through
  the points) is cut so too where its point is on a member's face and its
  axis runs through that member (a click on its far side); on the near
  face it ends there already. A member lying on a plane has its axis off
  the points: only a point inside a member counts (members lapped on a
  plane stay so). The far end so cut that meets a member end to end closes
  the corner (*Frames of members*: a square butt, `closing`). Ends that
  would meet leave nothing between them: refused (`nothing is left between
  them`). The member keeps the points given (`build_edit` places it anew
  from them, cut again). `build_preview` answers `points`: `{"start":
  {"on", "name", "cut"}, "end": {...}, "lies": "plane" | "free"}`, the
  member each point is on or in (its component and name, or null), whether
  that end was cut back, and whether the member lies on `at.geometry` or
  is free; its `length.value` is the length after the cuts.

### Members along an edge

`build_place` takes `along`: a member laid along a straight edge, lying
on a face beside it (a batten along a plate's edge, flush with it):

```json
{"cmd": "build_place", "part": {"source": "S1", "config": "28x45"},
 "along": {"occurrence": "",
           "edge": {"body": "F1.b0", "edge": "E{F1:side0|F1:top}"},
           "face": {"body": "F1.b0", "face": "F1:top"},
           "inset": 10, "start": 50, "end": 20, "lift": 5},
 "lie": "flat"}
```

- `occurrence` is the path from the BUILD host to the component the edge
  and the face are in (empty: the host's own bodies); `edge` a straight
  edge and `face` the planar face the member lies on, which decides the
  side of the edge it is on. The edge is taken onto the face's plane.
- The member runs the edge from end to end, its side flush with the edge
  and its underside on the face. The offsets are values (numbers in mm or
  expressions), 0 when left out: `inset` across the face away from the
  edge (negative out over it), `start` and `end` along the edge at each
  end (positive shortens, negative runs past the end), `lift` off the face
  along its normal.
- The edge's **start** is the end from which, looking along the edge with
  the face's normal up, the face lies on the left (the edge frame's start,
  below); `start` is measured from it.
- `lie` turns it about its axis as for a member by two points: `flat`
  (the default) puts the section's smaller dimension up, `edge` the larger
  one. `rotate`, `to`, `length`, `spacing`, `mitre`, `tilt` and
  `at.geometry` are refused with it: the edge and its offsets give the
  member's place and length.
- It is placed **associatively**: an `edge_frame` feature (below) keeps
  the edge, the face and the offsets, before the member's derived part;
  the member's `bound_length` runs from the frame `start` along z to the
  plane of the frame `end` (its length is the edge's less `start` and
  `end`), and its `rigid` joint (flipped) is between its `end_a` frame and
  `start`, shifted by half its section so that it lies flush. So a change
  of the body the edge is on (its length, width or thickness) moves and
  resizes the member on recompute, the offsets kept. The edge frame is in
  the component record's `adds`, so `build_remove` takes it with the
  member.
- A curved edge is refused (`the edge is curved: a member along an edge
  needs a straight edge`), as are a face that is not flat, an edge that
  does not run along the face and offsets that leave nothing of the edge;
  the messages name no edge or face (the place is painted). After it is
  placed, a lost edge or face fails the edge frame in words, as other
  features' lost references do, and the member keeps its last length.
- The answer's `place` is `edge`. `build_preview` with `along` answers as
  for any placing (`frame`, `length.value` the run's length, `box`).
- `build_parts` gives such a member `along`: `{"feature", "joint",
  "lie"}`, its edge frame (whose definition has the edge, the face and the
  offsets), its joint and how it lies (`flat` or `edge`); null for other
  parts.
- **Along a sketch line** (*Along sketch lines*): `edge` may
  be a sketch line (`{"sketch", "curve"}`) with no `face`; the member
  follows the line, sits on it as `align` says (`center` by default) and
  is turned by `rotate` (quarter turns) and run the other way by `flip`;
  `lie` is refused with it, and `align` along a body's edge.
- **Editing** (`build_edit`): `along` (`{"occurrence", "edge", "face",
  "inset", "start", "end", "lift"}`, each left out kept) changes the edge
  frame; `lie` turns the member; `config` changes its row. With any of
  them the joint's turn and the shift that keeps the member flush and on
  the face are worked out again for the lie and the row's section, and
  `parameters` and `ends` may come along; one undo step (`Edit <name>`),
  `changed` lists `along`, `lie`, `config`, `parameters`, `ends`. The
  edge, the face and the offsets are checked as when placing. `length`,
  `rotate`, `flip`, `at`, `tilt`, `machining`, `cuts`, `to` and `grade`
  are refused with them (edit them apart); `along` on a member not placed
  along an edge is refused.

### edge_frame

```json
{"type": "edge_frame", "occurrence": "O3",
 "edge": {"body": "F2.b0", "edge": "E{F2:side0|F2:top}"},
 "face": {"body": "F2.b0", "face": "F2:top"},
 "inset": 10, "start": 50, "end": 20, "lift": 5}
```

`EdgeFrame<n>` (`core/model/src/features/edge_frame.rs`) is
a feature of the component that places the member (the BUILD host): two
frames along a straight edge on a planar face, `<feature>:mount(start)`
and `<feature>:mount(end)`, which joints and bound lengths name as a
derived part's frames (`{"mount": "F9:mount(start)"}`). `occurrence`,
`edge`, `face` and the offsets `inset`, `start`, `end` and `lift`
(lengths, 0 when left out) are as `along`'s above. The edge and the face
are geometry of the component the path ends in, taken into the feature's
component through the occurrences' placements at its point of the
timeline, as a bound length's are, and where a flexible occurrence on the
path has them. A sketch line, and the lines its ends meet, are that
component's too; a line of any other component is refused in words. When
Replace Component's replacement has no counterpart of such a line, the
feature stays and fails, saying so.

- Both frames have z along the edge from its start to its end, x across
  the face away from the edge and y the face's outward normal. `start` is
  at the edge's start moved `start` along it, `end` at its end moved
  `end` back along it; both are moved `inset` along x and `lift` along y.
  The distance between them along z is the edge's length less `start`
  and `end`.
- It fails in words for a curved edge, a face that is not planar, an
  edge not parallel to the face, offsets that leave no length, and a lost
  edge or face. Its frames are not stored with the results (evaluated
  again when a design opens), as a derived part's are not.
- Along a sketch line: `edge` is one line of a planar or a
  3D sketch and `face` is left out. Both frames have z along the line
  from its start to its end (`"reversed": true`: from its end to its
  start), y the sketch's normal square to the line (a 3D sketch's line:
  the component's Z square to it, its Y for a line along Z) and x `y × z`;
  `inset` and `lift` move them along x and y. An arc, a circle, an
  ellipse or a spline fails it in words: members go along straight lines
  only.
- Along a sketch line, `start_meets` and `end_meets` ([Joint
  conditions](#joint-conditions)) keep the joint the member's end A (at `start`) or
  end B (at `end`) is in: `{"to", "edge", "section", "own"}`. `to` is
  `near_side` (the end's section middle on the side of the other member
  facing it), `far_side` (on its far side) or `corner` (a shared miter's
  long point: the end square to its line through the point where the
  outer sides of both members cross; the other member's end there is its
  line's end nearer this one); `edge` the other member's sketch line, in
  the same component; `section` and `own` the other member's and this
  one's section across their lines, `[x min, x max, y min, y max]` in mm
  in the frame of each line as it runs from its start to its end (x and y
  as above, `reversed` left out). The end is worked out from both lines
  at every evaluation and `start` or `end` adds to it; a line along the
  other one fails the feature in words.
- `start_angle` and `end_angle` (angles): at an end whose
  joint is `corner`, the shared miter's cut angle, measured from both
  lines at every evaluation into the feature's own reference parameter
  (as a bound length's): half the turn from the member's way out of the
  corner into the other member's line, so both members are cut on the
  corner's bisector. The member's derived part takes it as the end's cut
  angle (`ends.a.angle` or `ends.b.angle` naming the parameter). A new
  one is given its first value as a number; a parameter of another
  feature or a user parameter is refused. At an end that is not `corner`
  it is not measured and keeps its last value.
- `start_trim` and `end_trim`: that end is where a face cuts the member; its
  offset and its joint are not used then
  ([Ends trimmed to a face](#ends-trimmed-to-a-face)).

### Spacing sets

`build_place` with `spacing` places a member and repeats it: studs,
joists, rafters (a centre distance), deck boards, fence boards and
cladding (a board row: a gap).

```json
{"cmd": "build_place", "part": {"source": "S1", "config": "48x198"},
 "at": {"occurrence": "O3", "geometry": {"mount": "F9:mount(face_yn)"}},
 "length": {"bind": {"occurrence": "O4", "geometry": {"mount": "F12:mount(face_yp)"}}},
 "spacing": {"mode": "centre", "distance": 400}}
```

`spacing` is `{"mode", "distance", "count", "from", "to", "along",
"length", "fit"}`:

- `mode`: `centre` (the default: `distance` is the centre distance) or
  `gap` (a board row: `distance` is the gap between boards).
- **On a side** (`at` on a member's side or slot, the base placement a
  side placement): the members stand along the host member, the first
  flush with `from` (an offset of its near face from end A, default 0)
  and the last flush with `to` (its far face's offset from end A; default
  end B, and then the last is bound from end B, so it stays flush when the
  host's length changes). A set between two members is this with
  `length` bound to the second member (as above): the members stand on
  the first and reach the second, each with its own bound length.
- **Otherwise** (members by two points, or one at a point): `along`
  (a direction in the host's coordinates, required) and `length` (the
  span along it, required): the first member is the one `at` and `to`
  give, the others moved along `along`.
- The span is from the first member's near face to the last one's far
  face. With `w` the member's width along the set (its box along it):
  - `centre`: the members at 0, d, 2d, ... and the last at `span - w`;
    the count is `ceil((span - w) / d) + 1` (the last space is at most
    `d`);
  - `gap`: the step is `w + gap`; with `fit` `cut` (the default) the count
    is `ceil(span / (w + gap))` and the last board is ripped to
    what is left (a `rip` cut, *Joinery*, when less than `w`); with `fit`
    `spread` the count is `floor((span + gap) / (w + gap))` and the gaps
    are widened so that the last board ends at the span. Profiled boards
    that join are laid edge to edge instead (*Profiled boards* below).
  - `count` (optional) fixes the count instead: `centre` spreads the
    members evenly over the span, `gap` spreads the gaps; `0` (in
    `build_edit`) goes back to the count from the span.
- `build_preview` with `spacing` answers the first member as a placing does
  and adds `spacing`: `{count, frames, rip}` (each member's own axes at its
  end A, and whether the last is ripped); `analysis_shape` with the same
  fields gives every member's bodies.
- One member is placed when the span holds only one. A refusal of any
  member refuses the whole set.
- The answer's `component` is the first member (the set's **lead**),
  `set` lists every member's component, `count` their number; undo step
  `Place <designation> x<count>`.
- The lead's record keeps the set (`spacing`: the definition and the base
  placement, the part as `{"source", "config"}`); every member's record
  has `set`, the lead's component. `build_parts` gives both.
- **Editing the set**: `build_edit` with `spacing` (any of its fields; `{}`
  lays the set out again from where the members are, after the host or
  the span changed) and optionally `config` acts on the whole set, through
  any of its members: the members are laid out anew in one undo step. The
  first `min(old, new)` members keep their components (their joints,
  bound lengths and lengths are made anew; connectors and junctions on
  them stay), new ones are added after them, extra ones removed as by
  `build_remove` (what is joined to them stays where it is, with what is
  joined to that). `changed` has `spacing` (and `config`); the answer adds
  `set` and `count`.
- `build_remove` with `"set": true` removes every member of the set;
  without it one member goes and the set keeps the others (laying it out
  again counts what is left as its members).

### Wood fasteners

`build_connect` at a junction of two members with a wood fastener as
`part` drives screws or nails through one member into the other:

```json
{"cmd": "build_connect", "junction": "C5:end_a|C3:face_xp",
 "part": {"library": "mitcad-parts", "url": "...", "rev": "...", "component": "wood-screw"},
 "count": 2}
```

- **Which way.** An end on a side (`T`, and an `L` whose end meets the
  other's side or end face): through the member whose side it is (`b`)
  into the end of `a`, along `a`'s axis, from `b`'s far face; at a cut
  end met by its cut face square to the cut face, the contact
  the cut face within `b` (a rafter nailed through the ridge board into
  its plumb cut end, horizontally). Two members
  crossing or lying on each other (`cross`): through the newer (`a`) into
  `b`, square to both axes, from `a`'s far side. Ends meeting on one axis
  (`inline`) are refused (`an inline joint takes a plate`).
- **Where.** `count` (default 2) fasteners in a row along the longer side
  of the contact (the end's section on the side face, or the members'
  overlap), centred across it, at `(i + 0.5) / count` of its length.
- **The size.** `part.config` names the row. Left out, for a source with
  rows: the diameter is the largest row's `wood.diameter` not over the
  thinner member's smaller section dimension / 7 (else the smallest
  diameter); the length the shortest of that diameter at least the
  thickness gone through + 8 × the diameter (else the longest).
  `build_junctions` gives the numbers for a picker (`wood` below).
- **Seating**. A wood screw or nail is driven until its head
  top lies on the unchanged entry face. `build.wood.seat` can name a mount
  frame or use `head_top` / `head_underside`. A named frame has z along the
  shaft. Without one, `head_top` is the least body coordinate along the
  source's axis-aligned shaft; oblique library parts must supply a frame.
  Pan, hex, washer, button and socket heads default to `head_underside`
  (the existing axis bearing frame); other wood screws and nails default
  to `head_top`. A non-wood bolt keeps its existing bearing placement.
  Nominal `wood.length` and row selection are unchanged: a head K mm
  behind the axis is driven K mm deeper, with tip and embedment increased
  by K. A countersunk source already starting at its axis needs no shift,
  and keeps its tip at L. No head holes are cut; intentional head/shank
  overlap with wood is not an error of the frame's fastening checks.
  Fasteners on a metal connector keep their hole's bearing placement.
  Swap Fastener recomputes seating from the new source and selected row
  while keeping the member's entry frame, component and joint.
  `build_parts.parts[].seating` gives the measured `head_top_distance`
  from the entry face (negative stands proud, positive is sunk) and
  `tip_distance`, in millimetres; both come from the placed body's bounds
  for an axis-aligned source (otherwise `seating` is null), whatever way
  the fastener is driven (a sloped roof's too). With them `members` and
  `of`: how many of its junction's members its shaft passes
  through (its points from the entry face to the tip, every half
  millimetre, in a member's material) and how many the junction has.
- **Warnings, not refusals** (in `warnings`, `d` the diameter):
  - the embedment (the length less the thickness gone through) under
    6 × `d`: `screw 1 embeds 22 mm in Beam1: at least 30 mm` (the
    members by their component names);
  - a fastener nearer than 3 × `d` to an edge of the contact:
    `screw 2 is 10 mm from an edge: at least 15 mm`;
  - nearer than 10 × `d` to an end of the member it goes through, along
    that member's axis: `screw 1 is 37 mm from the end of C3: at least
    50 mm`;
  - longer than both members together: `screw 1 goes through C5`.
- **What is made.** One component per fastener (role `fastener`, its
  source the wood fastener's), each with a `rigid` joint, flipped, between
  its `axis` frame and the member it is driven from, at its entry point
  (that member's `end_a` frame with a `frame_override`: the entry point,
  z out of the member towards the head). The first is the answer's
  `component`; its record's `adds` lists the others, and `build_remove` of
  it takes them all. Every one's record has `junction`. No holes are cut.
- `build_preview` with the same fields answers `fasteners` (`{frame, at}`
  per fastener, `at` the joint's frame in the design), `fastener_parts`,
  `size` (`{config, diameter, length}`) and `warnings`.

### Brackets, hangers and post bases

`build_connect` with a connector whose `placement` is `outer` fits it by
the members' sections and places it on their outer faces:

- `fit.kind` `hanger` and `angle` go on a junction with an end on a side
  (`T`, `L`); `post_base` on a member's free end, named instead of a
  junction: `"end": {"component": "C3", "end": "a"}`.
- `fit.section` `[a, b]`: the member that is carried (`a`; the post) has
  that section, either way round, within 1 mm; `fit.width` `[min, max]`:
  its smaller section dimension is within it. Otherwise refused (`the
  hanger fits 48 × 148, C5 is 48 × 123`). A slot connector at a junction
  of members, or an outer one at a junction of slot profiles, is refused.
- The connector's first mate's frame (`mount`; its `to`, `face` or `end`,
  is not read) is placed by a `rigid` joint, flipped, on `b`'s (the
  post's) `end_a` frame with a `frame_override` whose z points out of `b`
  towards the connector; so in the connector's design the `mount` frame's
  z points into the carrier or the post. Where the `mount` frame goes, its
  axes in the connector's design:
  - `hanger`: at the middle of `a`'s end on `b`'s face, z into `b`, x the
    direction of `a`'s section most up (the host's +Z; of a vertical `a`,
    its +X);
  - `angle`: on `b`'s face at the middle of the edge where `a`'s chosen
    side meets it, z into `b`, x that side's outward normal; `side`
    (`x+`, `x-`, `y+`, `y-` of `a`'s section; default the larger side,
    `y+` when W ≥ T, else `x+`) chooses it;
  - `post_base`: at the middle of the end, z into the member along its
    axis, x its +X.
- Its fasteners: one per hole frame of each `fasteners` entry, a `rigid`
  joint, flipped, between the fastener's `axis` frame and the hole frame;
  the warnings above (embedment into `on`, edges) apply to each.
- The answer and the record as a slot connector's (`adds`, `junction`).

### Joinery

`build_connect` with `joint` instead of `part` cuts the members:

```json
{"cmd": "build_connect", "junction": "C7:end_b|C6:side", "joint": {"kind": "half_lap"}}
```

`joint` is `{"kind", "depth", "on"}`:

- `housing` (an end on a side): a pocket in `b` the size of `a`'s
  section where it meets, `depth` deep (default a third of `b`'s
  thickness there, at most 15 mm);
- `notch` (members crossing or lying on each other): a cut in `on`
  (default `a`) the size of the other's section across it, `depth` deep
  (default their overlap, or a third of `on`'s thickness when they only
  touch);
- `half_lap` (members crossing in one plane, overlapping): both are cut
  over their overlap, `a` from below and `b` from above (along `a`'s axis
  × `b`'s, turned towards the host's +Z), `a` by `depth` (default half
  the overlap's thickness) and `b` by the rest. Members that do not
  overlap are refused (`a half-lap needs the members overlapping`).

The cuts are kept in the members' derived parts, in `cuts` (beside
`ends`):

```json
{"type": "derived_part", "source": "S1", "config": "48x148", "parameters": {"L": "d12"},
 "cuts": [{"kind": "half_lap", "with": "C7", "junction": "C7:end_b|C6:side",
           "origin": [-74, 0, "d12 - 148"], "x": [1, 0, 0], "y": [0, 1, 0],
           "size": [148, 24, 148], "depth": 24}]}
```

- Each is a box in the part's coordinates: from `origin` along `x`, `y`
  and their cross product by `size`; `origin` and `size` are values;
  `depth` (a number) is the depth the joint was asked for, kept to cut it
  anew.
  `kind` is `housing`, `notch`, `half_lap` or `rip` (a board ripped to the
  width left, *Spacing sets*), or `birdsmouth` (a rafter notched over a
  wall's top plate, *BUILD: timber frames*). `with` and `junction` name the other
  member and the junction.
- **Bound to the members.** The coordinate along the member is an
  expression: of the other member's slide when it slides on this one
  (`d20 + 24`), else of this member's length when the cut is nearer end B
  (`d12 - 148`), else a number. So a cut follows a joist moved along its
  beam and a member's end when its length changes. `build_edit` with
  `"cuts": "refit"` cuts the member's joinery anew from where the members
  are at that moment.
- The cuts are made inside the derived part after the end cuts; the cut
  list reads them from the definition. `build_remove` of a member takes the
  cuts `with` it out of the others.
- The answer: `component` null, `features` (the derived parts cut),
  `cuts` (`{component, kind, size}`), `warnings`; undo step `Connect
  half_lap`. `build_preview` with `joint` answers `cuts` likewise.

### Sheets on a face

`build_panel` with a sheet (`panel.mount: "face"`) picks a member's face
(a face frame, or a side face with `at.point`) and lays the sheet on it:

- `faces` (optional): more picks (`[{"occurrence", "geometry"}]`). The
  sheet covers the rectangle of the picked faces in the picked face's
  plane (x along the first member, y across); without `faces`, of every
  member face on that plane facing the same way.
- Its width and height, where they are parameters, are that rectangle's
  (numbers, not bound: placing it again sizes it again); a fixed size
  keeps its value and `fits` is false with `reason` when it does not cover
  the rectangle. `thickness` and `part.config` as for other panels.
- It is held by a `rigid` joint (not flipped) on the first member's face
  frame with a `frame_override`. The middle of the design's box at its
  sizes goes to the middle of the rectangle and the box's back (its least
  z) lies on the face, so the design may be drawn from a corner (a box
  from (0, 0, 0) to (W, H, T)) or centred; no frame of the sheet is read.
  The answer as for panels (`fits`, `bound` empty).

### Lists

Timber adds to the other answers (the cut list's timber rows: [The cut list](#the-cut-list)):

- `build_parts` adds to each part `kind` (`timber` or null), `grade`,
  `set` (the lead's component or null), `spacing` (the lead's: the
  definition and `count`), `cuts` (`{kind, with, junction, size}`), and
  `board` (a profiled board's `{profile, cover, joined}`, else null).
- `build_junctions` adds `wood` to a junction whose members are both
  timber: `{through, into, thickness, max_diameter, sections}` (the member a
  fastener goes through and the one it goes into, the thickness gone
  through, the largest diameter by the sizing rule, and `sections`
  `{"a": [W, T], "b": [W, T]}` for the pickers).
- `build_place`, `build_edit` take `grade` (text; null clears): the
  part's own grade, else its row's `material.grade`.

### Profiled boards

Tongue and groove boards, shiplap and feather-edge cladding and deck boards
(`build/profiled.rs`, tests `build/profiled_tests.rs`) are
timber members with a `board` block (docs/libraries.md, *Timber parts*):

```json
"board": {"profile": "tongue_and_groove", "cover": "112 mm", "area": 3123.5,
          "tongue": {"length": "8 mm", "thickness": "8 mm"}}
```

- `profile`: `tongue_and_groove`, `shiplap`, `feather_edge` or `deck`;
  `cover` the width a board covers in a row (a deck board's: its width,
  when left out); `area` the section's area in mm²; `tongue`, `overlap`,
  `edge_radius` and `grooves` the sizes of its joint or edges (a row's own
  through `build.rows`). The section's box lies as any member's (centred,
  `section.width` its full width along X, the thickness along Y), its
  visible face towards +Y.
- **Boards that join** (tongue and groove, shiplap, feather-edge) have
  two more frames: `groove` (kind `groove`) on the box's −X side, z −X,
  and `tongue` (kind `tongue`) the cover width on from it, z +X, both at
  y = 0 and z = 0, x along +Z. The tongue's edge goes under the next
  board (a shiplap's lip, a feather-edge board's thin edge).
- **Against another board.** `build_place` with `at.geometry` a board's
  `tongue` frame mates the new board's `groove` there (its `tongue` in a
  `groove` frame): a `rigid` joint, flipped, so the new board lies beside
  it the cover width on, tongue into groove, its ends level (its length as
  `length` gives). The profiles must match: both boards of one `profile`
  and thickness, with the same tongue (length and thickness) or overlap
  within 0.01 mm; otherwise refused (`the profiles do not match: the
  tongues of <new> and <target> differ`). The answer's `place` is `frame`.
- **Rows.** A spacing set in `gap` mode (*Spacing sets*) of boards that
  join, laid across their width (the set's direction along the board's X),
  is laid edge to edge: the step is the cover width `c`, no gap (a gap
  asked for is not kept, and `warnings` says so: `<part> joins edge to
  edge: laid without the gap of 5 mm`), the count `ceil((span - (w - c)) /
  c)` with `w` the full width, and the last board ripped to what is left
  (`span - (n - 1) × c`) when that is less than `w`. `fit` `spread` lays
  them as `cut`; a `count` lays that many edge to edge (refused when they
  do not fit the span). Deck boards, and boards laid another way, keep the
  gap and the rules above.
- **Lists.** A profiled board's `mass` and `volume` come from its
  `board.area`. With profiled boards the cut list adds `profiled: true`,
  each row `profile`, `cover` (mm) and `area` (m², the area covered: the
  cover width × length × quantity; a ripped board covers what is left of
  it up to its cover width), and `totals.area`. `build_parts` gives each
  part's `board`.

### Pickers

`library_search` and `library_build_candidates` (*Library commands*):

- `role: "profile"` with `kind: "timber"` lists timber only; `role:
  "profile"` without `kind` lists no timber (the Profile picker).
- `role: "panel"` with `mount: "face"` lists sheets; without `mount`, no
  sheets.
- A junction with `wood` (from `build_junctions`) is offered wood
  fasteners and outer connectors whose `fit` fits its members, and no
  slot connectors; a junction without `wood` is offered what fits a slot
  junction.

### Frames of members

Three rules for frames of members (code `build/place.rs`; tests
`build/close_tests.rs`):

- **A member on the ground lies flat or on edge.** `build_place`'s `lie`
  (*Members by two points*) also turns a member placed on the ground
  along `at.direction`: on a plane or a face (the plane's normal is "up")
  or grounded (the host's +Z): `flat` puts the section's smaller dimension
  across the plane, `edge` the larger one. A member standing square to the
  plane keeps its X along the host's X. Without `lie` (Profile) the
  placement is a profile's.
- **A member on a member's end lies as that member does.** A timber
  member placed on a timber member's end, straight on or turned at a
  corner, has its thickness axis (its section's smaller side) parallel to
  the target's where the direction allows it: the end frame's x is turned
  a quarter about the new axis when only that does (straight on, a
  `frame_override` with `x_axis` only). Two boards of one size meet with
  ends of the same width and flush faces. `rotate` and `flip` turn it
  further; a square section, or a slot profile, is placed without the
  turn.
- **Closing a frame.** A part placed on an end (`place` `end`) whose length
  is bound (`length.bind`) to a member its far end meets end to end, as a
  corner, gets that end made as its start: the ray from its start along
  its axis meets the member, not along the member's axis, within the
  member's section size of one of its ends (as `build_junctions` finds an
  `L`), and the member is not the one the start is on. Then:
  - with the start mitred (a cut at the end that meets, a corner's shared
    mitre), both ends at the corner get a shared mitre, each by half the
    angle between the axes (45° in a square frame), leaning towards the
    other's axis away from the corner, and the bound length's `mode` is
    `through`: the length runs to the member's outer side, the long point,
    so the outer corners meet;
  - with the start square, the bound length's `mode` is `face`: a square
    butt on the member's face, never into it.

  The bound length stays: moving either member (a length changed, a joint
  dragged) keeps the corner. `build_preview` answers it as `closing`:
  `{component, end ("a" or "b": the member's end at the corner), mitre
  ("shared" or "none"), angle}`, null when the placing closes no corner;
  its `length.mode` is the mode the length gets.

### Resting, lying as the host, typed corners

Four more rules (code `build/place.rs`, `build/spacing.rs`; tests
`build/close_tests.rs`, `build/timber_tests.rs`):

- **A member lying on a plane rests on it.** A part placed on the ground
  (`place` `grounded`: on the host's XY plane; `geometry`: on a picked
  plane or planar face) with `at.direction` along the plane is lifted
  along the plane's normal until its box's lowest point is on the plane:
  it lies on the normal's side (+Z on XY, +Y on XZ, +X on YZ, a face's
  outward side), not centred on the plane, timber and slot profiles
  alike, as `lie`, `rotate` and `flip` turn it. On a picked plane or face
  the lift is in the joint's override's origin (its `relative` one, or
  `frame_override.origin` where a design holds that), and a bound
  length's ray starts from the lifted axis; `build_edit`'s `rotate` and
  `flip` lift it anew, so it keeps resting. A part standing along the
  normal (or without `at.direction`) stands on its end. An
  `at.offset` lifts it further, as the override's `shift`
  apart from the rest.
- **A member on a member's side lies as that member does.** A timber
  member placed standing on a timber member's side (`place` `side`, not
  tilted) is turned a quarter about its axis when only that puts its
  section's thickness axis parallel to the target's or, where its axis
  takes the target's thickness axis (on the target's wide face), its
  width axis parallel to the target's width axis: same-size members have
  flush sides. The turn is the joint's own frame override (`a.frame_override`
  with `x_axis`), so the slide along the side and its offsets are a side
  placement's; `rotate` turns it further, and a `flip` edit sets the turn
  anew for the end that then meets. A square section, or a slot profile,
  is placed without the turn.
- **A typed length closes a corner too.** A part placed on an end whose
  typed length (`length` a value) ends on the face or the outer side of a
  member it meets as a corner (as *Closing a frame* finds it, the far
  end within 0.05 mm of that face or side) closes the corner as a bound
  length does: ending on the outer side after a mitred start, both ends
  get the shared mitre; on the face, a square butt. A typed length that
  ends inside the member gets a warning naming the two lengths that would
  meet it. `build_preview` answers it as `closing`. Its axis must run
  through the member, not along one of its faces. A member by two points
  (`place` `points`, whose start is square) with the points' distance or
  a typed length gets the same: a square butt where it ends on the
  member's face, else the warning; a bound length keeps the mode given.
  With the points' distance, an end in the member (or, free, on its outer
  side) is cut back to its face first (*Members by two
  points*): the square butt, no warning.
- **A set on a side starts at the typed offset.** In a spacing set on a
  side whose base placement has `at.offset` (the app's Offset and From)
  and no `spacing.from` or `spacing.to`: from end A (or the middle) the
  first member's near face is where that offset puts it; from end B the
  last member's far face.

## BUILD: timber frames

A wall, floor or roof frame of timber members made from a few values,
edited afterwards as one. Its members are ordinary BUILD
parts (*BUILD: timber construction*): grounded members by two points of
the library's timber, in the cut list, junctions and lists like any
other. The app's Wall and Floor / Roof make them and Timber
Frame lays them out again (`app/COMMANDS.md`, *Timber*). Code:
`core/model-build/src/frames.rs`; tests `core/model-tests/build-frames/src/frame_tests.rs`.

```json
{"cmd": "build_frame", "kind": "wall", "part": {"source": "S1", "config": "48x98"},
 "start": [0, 0, 0], "end": [3600, 0, 0], "height": "2400 mm", "spacing": 600,
 "openings": [{"offset": 600, "width": 900, "height": 1200, "sill": 900}],
 "fastener": {"library": "mitcad-parts", "url": "...", "rev": "...", "component": "wood-screw"}}
```

`build_frame` ([Classes](#classes)) takes `kind` (`wall`, `floor` or `roof`),
`part` (the members' timber: studs, joists, rafters; `role: profile`,
`kind: timber`, cut to length, with its `section`) and, by kind, the fields
below. Points are in the BUILD host's coordinates, lengths values (mm or
an expression), openings numbers in mm. `name` (optional) names the frame
(`Wall 1`, `Floor 1`, `Roof 1` by default; unique among the frames); the
members' components are named after it and their role (`Wall 1 stud
(3)`). `fastener` (optional) is a wood fastener: two of them, sized from
the members (*Wood fasteners*' default), are driven at every junction of
two of the frame's members that has no connector; a junction they are
refused at is left as it is.

- **A wall** (`kind: wall`): `start` and `end`, its centre line at its
  base (made level with the start); `height` (default 2400 mm, the
  underside of the bottom plate to the top of the top plate); `spacing`
  (the studs' centre distance, default 600); `plates` `{bottom, top}`
  (1 or 2 each, default 1); `plate` and `header` (parts, default `part`);
  `openings` `[{offset, width, height, sill}]` (`offset` from the start
  along the wall to the rough opening's near side, `sill` its underside's
  height above the base; 0 or left out: a door); `joins` `{start, end,
  start_on}`: the wall frames (any member of each) its ends butt against,
  `start_on: end` when instead that wall's end face butts
  against this wall's side at its start (left out: `side`); `corner`:
  how they meet those walls, `butt`, `lapped` or `straight` (a start on
  an end face continues in line, its ends otherwise butting); left out:
  `lapped`. It is kept in the definition and changed with `build_edit`.
  - The plates lie flat, the studs stand with the larger section size
    across the wall: the wall's depth is the stud's larger size. The end
    studs stand flush with its ends; the others at `k × spacing` from its
    start (centres), one that would touch the end stud left out.
  - **Spliced plates**: a bottom or top plate longer than the
    plate's timber's longest (its `length.max`, else its longest stock
    length) is made of pieces butted end to end, from end A each as long as
    the longest stock length allows (at most its longest), the last one the
    remainder; each piece at least the timber's least length (and two stud
    thicknesses). Each joint lies over the centre of a stud that bears on
    the plate (one reaching the top plates for a top plate, one standing
    on the bottom plates for a bottom plate: studs, king studs, junction
    studs, trimmer and cripple studs), the farthest that keeps the piece
    within the stock length; where no stud is in reach a **backing stud**
    goes in (full height, `stud.splice.<n>`, as far along as the piece may
    run, beside the openings' framing and the other studs). The joints of
    a second plate (`plates.top: 2` or `plates.bottom: 2`) are at least a
    stud spacing from the first's (else a warning, `Wall 1: the joints of
    its top plates are less than a stud spacing apart`). A bottom plate is
    cut at its doors first, each run spliced alone. A plate's first piece
    keeps its place (`plate.top.0`, so a top plate leads the frame),
    the others `plate.top.0.1`, `plate.top.0.2`, ...; a bottom plate's
    pieces are `plate.bottom.0.0`, `plate.bottom.0.1`, ... as at its doors.
    The pieces are ordinary members: the cut list lists each, cut from the
    stock. A frame's `fastener` goes at the junction of each piece with
    the stud under the joint (each piece's end over half the stud); the
    pieces' own butt joint is an `inline` junction, which takes no wood
    fastener (`an inline joint takes a plate`), so it gets none. The wall is
    refused only when a piece cannot be made at all (no stud and no room
    for a backing stud within reach: `Wall 1: its top plate from 0 to
    7819 mm is longer than its timber's longest, 6000 mm, and no stud can
    take a joint between ...`) or another member is longer than its
    timber (a stud taller than the stock: `Wall 1: the stud stud.start:
    the length 6904 mm is longer than the part's longest, 6000 mm`).
    A plate no longer than the timber's longest stays one piece.
    Tests: `core/model-tests/build-timber/src/wall_splice_tests.rs`.
  - An opening: king studs (full height) and trimmer studs (the bottom
    plate to the header) on each side; a header on edge between the king
    studs on the trimmers, of as many plies as the wall's depth takes
    (`floor(depth / thickness)`, two 48 mm plies in a 98 wall); a window's
    sill flat between the trimmers; cripple studs at the stud places in
    the opening, above the header and below the sill. A door cuts the
    bottom plates. The studs at the opening's place give way. Refused:
    an opening that does not fit between the end studs, openings whose
    studs overlap, a header above the top plate, a sill below the bottom
    plate.
  - **Load-bearing or not** (`load_bearing`; kept in the
    definition and changed with `build_edit`): `true` or left out
    frames the openings as above; `false` (a
    partition, the app's default for a new wall) leaves the trimmer studs
    out: the king studs stand at the opening's sides (`opening.<n>.king.a`
    from `offset - thickness`, `.king.b` from `offset + width`), and one
    header lies flat between them, its wide face down as a plate
    (`opening.<n>.header`, role `flat header`, the `header` part, from
    `offset` to `offset + width`); the cripple studs above start at its
    top, the sill and the cripple studs below are as above. The opening's
    framing is a stud narrower on each side, so an opening fits nearer the
    end studs. The preview's `roles` and the cut list follow it.
  - **Butting** (`corner: butt`): a wall's end in `joins`
    stops at the face of the wall it names (on the side the wall is on),
    its end stud and plates square against it, neither lapped nor notched.
    That wall is neither run on, lapped nor notched; it gets a backing
    stud on each side of the joining wall (its keys as at a T,
    `junction.<wall>.<end>.a` and `.b`), one that would take its end
    stud's place left out, so the sheathing of both walls has a stud
    behind its edges at the junction. With `joins.start_on: end` that
    wall's end face butts against this wall's side: that wall is not
    changed at all, this one runs from its own start and gets the backing
    studs on each side of that wall's centre line where they fit
    (`junction.<that wall>.0.a`, `.b`). Either way the walls stay joined:
    editing one lays the other out again.
  - **Corners and T-junctions** (`corner: lapped`, left out): a wall's end
    in `joins` stops at the face of the wall it names (on the side the
    wall is on); that wall gets a stud for each wall that joins it: where
    the joining wall's centre line
    meets it within that wall's depth of its end, a corner (it runs on to
    the joining wall's outer face, the stud just inside the corner), else
    a T (a stud on each side of the joining wall). A wall that joins
    another one lays that one out again with it. At a corner the plates
    lap: where each wall has one plate (at the top, and at
    the bottom), both run to the corner's outer faces and are half-lapped
    over the other wall's depth (a `half_lap` cut each, no `junction`,
    `with` the other wall's lead), the joining wall's half outside (the
    upper half of a top plate, the lower half of a bottom plate); with two,
    the joining wall's outer plate (the upper top plate, the lower bottom
    plate) runs over the corner to the other wall's outer face and the other
    wall's stops at the joining wall's inner face, the inner plates as at a
    butt. At a T the plates butt.
  - **A wall started on another wall's side**: with `square:
    true` and `joins.start`, `start` is a point on that wall's side (a
    click; within its depth of its ends) and the wall starts square to it,
    at its base, towards the side the point is on (the end's side when the
    point is on its centre line, else its left). With `corner: butt`:
    - **from the side** (`side`): its centre line starts at the point's
      place along the wall (snapped, or From and Offset, below), but at
      least half its own depth from the wall's end faces (it never hangs
      past an end: its outer face at most flush with the end face); it
      butts against that wall's side, which gets the backing studs;
    - **from an end** (`end`): a point on one of the wall's end faces
      (within 0.5 mm of the face and inside its depth, or beyond the end;
      the faces where its plates end) starts it beyond that end, its
      side against the end face: its centre line half its own depth past
      the face, its start flush with the wall's side away from the side it
      runs to (the end's side first here, then the point's). It stays
      joined to the wall (`joins.start_on: end`): that wall is not changed,
      the new wall gets the backing studs where it meets it.

    With `corner: lapped` (or left out):
    - an **L corner** when the point is near one of its ends (within half
      its stud spacing, at least its depth, at most half its length): the
      new wall's centre line starts at that end of the wall's centre line;
    - a **T** elsewhere: its centre line starts at the point's place along
      the wall.

    **From and Offset**: on the side its place along the wall
    is measured as a side placement's, between the wall's end
    faces (where its plates end): `from` `a` (end A to the new wall's
    near face), `b` (end B to its far face) or `middle` (the middle to its
    centre line, positive towards end B), `offset` that distance (a value;
    0 is flush with that end, or centred). Without either, the point
    decides, snapped: flush with an end when the new wall's face would be
    within its depth of that end (butting; lapped: within the L corner's
    reach above), centred within a quarter of its depth of the middle,
    else the point's place from the nearer end; `snap` (mm, optional) is
    the app's least snap distance, as `at.snap`. With either given (end A
    and 0 when one is left out) they place it, the point only choosing the
    side (never an end face). It never hangs past an end: a typed offset
    that would is made flush with that end, with the warning `<name>: flush
    with Wall 1's End A instead`. Butting, flush with an end is a clean
    corner: its outer face in the plane of that end face, its end stud and
    plates against the side, the wall's end stud outside it and a backing
    stud inside it; lapped, flush with an end is the L corner there, any
    other place a T.

    Its length runs from there: as far as `end` is along it (a second
    click, anywhere); else, unless `auto_end` is false, to the
    first wall frame its run meets: one it crosses (not one parallel to
    it), its centre line between that wall's end faces (not one it merely
    touches at a corner), beyond the side it starts from, their heights
    overlapping; the nearest along the run. It ends there butting against
    that wall's side as a start on a side does (`joins.end` that wall: its
    end stud and plates square against the side, a backing stud each side
    of it in that wall; with `corner: lapped` that wall's corner or T), its
    length to that wall's face. Else (nothing met, or `auto_end: false`)
    `length`. Refused without `end` or `length` when nothing is met, and
    when it would not reach beyond the wall's side (from an end, beyond its
    other side). The definition keeps the `start`, `end` and `joins`
    worked out (not `square`, `from`, `offset`, `snap`, `auto_end`). The
    answer, and `build_preview`'s with `frame`, add `junction`: `{kind
    ("side", "end", "L" or "T"), corner ("butt" or "lapped"), wall (its
    name), frame (its lead), end ("a" or "b" for an end or an L, else
    null), at (mm along the wall from its start to the new centre line),
    length (mm), from ("a", "b" or "middle"; null at an end), offset (mm;
    null at an end), to ({wall, frame, auto}: the wall its end butts
    against, `auto` true when its run met it, false for an end clicked on
    it; else null), run (mm: the new wall between the faces it butts
    against, from the wall's side, at an end from its far side)}`; null
    without `square`.

    **Straight** (`corner: straight`): a start on one of that
    wall's end faces continues it in line (`kind: "straight"`, `end` the
    end clicked): its centre line that wall's, its start on the end face,
    running away from it; the two walls are not joined (neither changes
    the other). On the side it starts as `butt` does.

  - **A wall started on another body's face** (case B): with
    `square: true`, no `joins.start` and `face` `{body, face, occurrence}`
    (the body's uid, the face's name and the occurrence that places it, its
    path from the root; left out: the body's first placement), `start` the
    click on the face. A Timber wall frame's member is case A above,
    recognised first (the app sends `joins.start` for it), so its
    behaviour does not change. The clicked body (an imported wall, a
    modelled solid, a loose Timber member, a floor frame's member) is not
    changed and not linked; everything comes from the geometry:
    - **side**: the face's outward side (its normal out of the body's
      material, `Kernel::face_plane`), never into or behind it;
      **direction**: square from it, along its normal; a face that is not
      vertical (its normal more than 0.001 off the horizontal) is refused
      (`<name> starts from a vertical face: the face of <body> clicked is
      not vertical`);
    - **base**: the floor under the click: the first body a line down from
      a millimetre in front of the click enters (`Kernel::segment_crossings`,
      a slab's top), else the face's bottom edge (its box,
      `Kernel::face_boxes`, else the body's), its bottom plate's underside
      there, `height` from it;
    - **along the face**: at the click, or `offset` from `from` (`a`, the
      face's end A: its left end seen from in front of it, `b` or
      `middle`), snapped as on a wall frame's side with `corner: butt`
      (flush with an end within the new wall's depth, centred within a
      quarter of it, else from the nearer end), never past an end;
    - **an end face** (narrower than the body is deep behind it: a solid
      wall's thin end) makes a corner: with `butt` (or `lapped`, which has
      nothing to lap here) its side against the end face, running to the
      side of the face's middle the end (else the click) is on, its start
      flush with the body's far side, longer than the face is wide
      (`kind: "face_end"`); with `straight` in line beyond it, its centre
      line the face's middle (`kind: "face_straight"`); a side face
      (`kind: "face"`) is the same with any corner.
    - Its length as a start on a wall frame's: `end`, else (unless
      `auto_end` is false) what its run meets first, else `length`. **The
      auto end** (both cases) stops the run at a wall frame
      (as above) or at **any other body's face** it meets nearer (the
      bodies shown other than timber frames' members), butting it (no
      link: `to.frame` null, `to.face` true). The nearest face along the
      run is taken: it looks along lines a quarter, half and
      three quarters of the wall's height up and 10 mm under its top (the
      wall over a door in the wall ahead), each at its centre line and a
      millimetre inside each of its sides (a post or a wall's end only its
      side meets); the body it starts on counts too, beyond its own face
      (a millimetre on), so a room modelled as one body ends it at its far
      wall.
    - The definition keeps the `start` and `end` worked out (the start at
      the base's height), not `face`. The junction's `kind` is `face`,
      `face_end` or `face_straight`, `wall` the body's name, `frame` null,
      `at` along the face from its end A, and `base` `{z, on ("floor",
      "face" or "origin"), body}` names what it stands on. Tests:
      `core/model-tests/build-frames/src/face_start_tests.rs`.
- **A floor or ceiling** (`kind: floor`): `outline` (a closed outline,
  three points at least, at its first point's height: the joists'
  underside), `spacing` (default 400), `direction` (the joists'; default
  square to the outline's first side, into it), `rim` (default `part`),
  `blocking` (rows of blocking, default 0), `openings` `[{offset: [a, b],
  size: [w, l]}]` (from the outline's least corner across the joists and
  along them), `trimmers` (default 2).
  - Rim joists on edge along every side, inside the outline; at a corner
    the side across the joists runs through (exact at square corners).
    Joists on edge at `k × spacing` from the outline's least point across
    them, from rim to rim (each place cut where the outline is open, as an
    L or a U), one that would touch a rim along the joists left out.
  - A row of blocking runs across the joists halfway (rows evenly along
    them), a block between each two neighbouring joists or rims.
  - An opening (a stair's): `trimmers` trimmer joists each side, full span;
    as many header joists each side between the inner trimmers; tail
    joists from the rims to the headers at the joist places inside it.
    Refused when it does not fit inside the rims with its trimmers.
- **A roof** (`kind: roof`): `walls` (two parallel wall frames, any member
  of each), `roof` (`gable`, the default, or `mono`), `pitch` (an angle,
  5 to 75 degrees; a gable's default 30; a mono-pitch roof's default from
  the walls' heights), `spacing` (the rafters', default 600), `overhang`
  (the rafters' horizontal run beyond the walls' outer faces, default
  300), `ridge` (default `part`).
  - The rafters stand on edge at the centre distance along the walls
    where both run (the first and last flush with those ends), each plumb
    cut at both ends (`ends` at the pitch: end A leaning up, its long
    point the bottom edge at the eave; end B leaning down, its long point
    the top edge) and notched by a **birdsmouth** over each wall's top
    plate: a `birdsmouth` cut (*Joinery*) in its derived part, the box
    under the top of the plate over its width, `with` the wall's lead. The
    seat is the plate's width, or less so that the notch is at most a
    third of the rafter's depth; a gable roof's rafters bear on the outer
    edge of each wall.
  - Gable: the rafters of each side run from the eave to a ridge board on
    edge halfway between the walls' outer faces, its top at the rafters'
    tops; the walls must be of one height. Mono-pitch: from the lower wall
    over the higher one, notched over both.
  - Warnings: a ridge board shallower than the rafters' plumb cut, a
    birdsmouth deeper than a third of the rafter, rafters that do not bear
    on a wall.
  - Its `fastener` goes at the junctions of its own members:
    through the ridge board into each rafter's plumb cut end, square to
    the cut, from the board's far side (*Cut ends* after *How junctions
    are found*); the two rafters of a pair are no junction, and a
    mono-pitch roof's rafters have none among them. The rafters are not
    fastened to the walls' plates (junctions of two frames).

The answer: `component` and `frame` (the lead), `frame_component` (the
frame's own component, below), `name`, `kind`, `members`
(`[{component, member}]`), `count`, `fasteners` (the junctions given
fasteners), `relaid` (other frames laid out again with it), `warnings`
(the frame's, the layout's, and the first ten fasteners' warnings),
`splices` (a wall's plates made of pieces: `[{plate, role,
at, pieces, longest}]`, `plate` the first piece's place, `at` the joints
in mm along the wall from its start, `longest` the longest piece); undo
step `Place wall frame Wall 1`, one step with the fasteners.

**A frame is a component of its own**. `build_frame` makes
a component named after the frame (`Wall 1`, `Floor 1`, `Roof 1`; `Wall 1
(1)` when a component has that name) in the BUILD host, placed at the
host's origin, and makes the frame's members, their fasteners and the
fasteners' joints inside it: the host gets one component per frame, not
its members, and a frame's Joints are only its own. Joints between frames
(a fastener connected by hand at a junction of two frames' members) stay
in the host, the common parent. Everything that works on a frame takes
its component as well as any member: `build_edit` with `frame` (laid out
again inside the same component, renamed with the frame), `build_preview`
with `frame` and `component`, `build_remove` with `set` (the members,
their fasteners and the component when nothing else is left in it; the
answer's `components` lists the parts, not the component),
`joins` and a roof's `walls`. The definition's points (`start`, `end`,
`outline`, `direction`) are in the component's coordinates, the host's
until the component is moved: a frame moved as one (its occurrence
moved) is laid out again where it is, and the frames around it read it
there; a frame edit's points are in the component's coordinates too.
`build_parts` gives each member `frame_component`; the lead's record keeps
it with the definition (`framing.component`). **A frame without its
own component** (a lead whose `framing` has no `component`) keeps its
members flat in their host: laid out again (MODIFY Timber Frame, or as a
frame another one depends on) they stay in the host, their fasteners
there too; nothing is re-parented, so paths other parts' joints and
bound lengths name stay valid. `build_frame` always makes a frame's
component. **The cut list** goes by frame: a frame's members are grouped
only with members of the same frame, each row names its frame (`frame`,
null for parts in no frame), the rows of parts in no frame first, then
each frame's by name; the stock is worked out over all of them. Tests:
`core/model-tests/build-frames/src/frame_component_tests.rs`.

**What is kept.** The lead (a wall's top plate, a floor's first rim, a
gable roof's ridge board, a mono-pitch roof's first rafter) keeps the
frame's definition in its record (`framing`: `{frame, count}`, its parts
as `{source, config}`, `joins` and `walls` as the frames' leads); every
member's record has `frame` (the lead) and `member`, its place in the
frame: `plate.top.0`, `plate.bottom.0` (`.0`, `.1`, ... when a door cuts
it or it is spliced; a spliced top plate's further pieces `plate.top.0.1`,
...), `stud.start`, `stud.end`, `stud.<k>`, `stud.splice.<n>`
(a backing stud under a plate's joint), `junction.<wall>.<end>`,
`opening.<n>.king.a`, `.trimmer.b`, `.header.<ply>`, `.sill`,
`.cripple.top.<k>`, `.cripple.bottom.<k>`; `rim.<side>`, `joist.<k>`,
`joist.<k>.tail.a`, `opening.<n>.trimmer.a.<i>`, `.header.b.<i>`,
`block.<row>.<k>`; `ridge`, `rafter.a.<k>`, `rafter.b.<k>`,
`rafter.<k>`. `build_parts` adds `frame`, `member` and the lead's
`framing` (`{definition, count}`).

**Editing a frame.** `build_edit` with `frame` (any of the fields above;
`{}` lays it out again as it is) and optionally `config` (the members'
row) through any member: the frame laid out again with these fields over
its definition, in one undo step `Edit Wall 1`. A wall's `length` moves
its end along it. The members whose place stays keep their components
(placed anew, their length, row and cuts; connectors on them stay), new
places are made, the others removed as by `build_remove` (what is joined
to them stays where it is, with what is joined to that); the frame's
fasteners are taken away and driven anew. The frames that depend on it
are laid out again too: the walls it joins and those that join it
(before and after the edit), and the roofs on any of these walls; one
that cannot be laid out stays as it was, with a warning. The
answer as `build_frame`'s, with `changed` (`frame`, `config`).
Members of a frame are otherwise ordinary parts: a member edited alone
(its length, ends) keeps its change until the frame is laid out again.

**Preview.** `build_preview` with `frame` (`build_frame`'s fields, or a
frame edit's with `component`) answers `place: "frame"`, `kind`, `name`,
`count`, `roles` (`{role: count}`), `members` (`[{member, role, start,
end, length, x, section}]` in the design: the axis, the section's X and
its `[W, T]`), `warnings`, `problems`, and for a wall `length` (as worked
out: the auto end's, mm) and `splices` (as `build_frame`'s). With
`square` it also answers `from_ends` `{a, b}`: where the end A and end B
that `from` names are in the design, the end faces of the wall it starts
on, on that wall's centre line at its base, or the ends of the body's face
at the new wall's base; null on a thin end face and without `square`.
**A refused preview** answers which frame it is and
what its start and auto end worked out: `name` (the default name given
first, `Wall 1`), `kind`, `junction`, `from_ends`, `length`, `count: 0`, no members,
and the reason in `problems` (the same as `build_frame`'s refusal, which
names the frame too).

**Removing.** `build_remove` with `"set": true` on a member removes the
whole frame with its fasteners. A lead removed alone hands the frame to
the next member. Walls that join a removed wall keep their layout until
they are laid out again (their join is then left out, with a warning).

## BUILD: choosing and swapping fasteners

The wood fastener of a timber frame and of a spacing set, its size and
count, and fasteners of a design made from another fastener where they
are. The app's Timber tool chooses them in its Frame and
Spacing modes, Swap Fastener swaps them (`app/COMMANDS.md`, *Timber* and
*Swap Fastener*). Code: `core/model-build/src/frames.rs`, `spacing.rs`,
`swap.rs`; tests `core/model-tests/build-timber/src/fastener_tests.rs`.

**A frame's fastener.** `build_frame` (and a frame's `build_edit`) takes
`fastener` (a wood screw or nail, *Wood fasteners*) and `fastener_count`
(how many at each junction, default 2). With a row in `fastener.config`
every junction gets that size (a nail `3.1x90`); without one each
junction's are sized from its members, as `build_connect` sizes them. The
definition keeps both: a frame laid out again drives the same fastener,
size and count. The warnings are `build_connect`'s (the first ten). The
fasteners of all the junctions are placed together and the design is
computed once for them; a frame, or a spacing set, that is cancelled while
they are computed is not placed at all.

**The default fastener**. The model takes the fastener it is
given; without `fastener` a frame has none. The app's Timber tool sends,
until the user chooses another, the library's default wood fastener:
the one marked `wood.default` (`docs/libraries.md`, *Timber parts*;
`library_build_candidates` with `kind: wood` lists it first). MitCad's
library marks **Wood screw, countersunk**, seated by its head's top
(flush with the wood, *Seating* below), not the pan-head **Connector
screw** (`head_underside`, for a metal connector's plate), which by name
came first and stood proud of every default frame. Without a mark the
app takes the first screw seated by its head's top. Tests:
`core/vcs/src/tests/library_build.rs` (the mark, the picker's order, the
shipped group file's one default) and `tools/cli/build-timber-test.cmake`
(the generated library's first wood fastener, a frame with it seated
flush).

**A spacing set's fasteners.** `build_place` with `spacing` takes
`spacing.fastener` and `spacing.fastener_count` (as a frame's; none: no
fasteners, the default). Each member is then fastened to its hosts: at
every junction of a member with a part outside the set that has no
connector (a joist on the beams it stands on and reaches, a deck board on
each joist it crosses), `fastener_count` of them as `build_connect` drives
them, in the same undo step as the set. The answer adds `fasteners`, the
junctions fastened, and its `warnings` the fasteners'. The set keeps them
in its definition: `build_edit` with `spacing` (which may change
`fastener` and `fastener_count`) takes the set's fasteners away and
drives them anew with the members, in its one undo step, and answers
`fasteners` too; `build_remove` with `"set": true` removes them with the
set. A set's fasteners are the wood fasteners at junctions of exactly one
of its members with another part; one connected there by hand is taken
away with them when the set is laid out again.

```json
{"cmd": "build_swap_fasteners", "fasteners": ["C41", "C42"],
 "part": {"library": "mitcad-parts", "url": "...", "rev": "...", "component": "ring-nail",
          "config": "3.1x90"}}
```

**Swapping fasteners.** `build_swap_fasteners` makes each fastener of
`fasteners` (components of
role `fastener`) from `part`, in place: the component, its occurrence,
its derived part (another source and row), its joint (holding it by the
new part's frame of the same kind) and its junction stay, so it stays
where it is and what removes or lists it finds it where it was; its name
becomes the new designation. One undo step, `Swap 2 fasteners for Ring
nail 3.1x90`.

- **Which can replace which.** A wood screw or nail (a `wood` block)
  only another wood fastener (`... is no wood screw or nail: C41 is
  driven into timber`); a connector's nut, screw or washer only another
  fastener without `wood`, and when both name slot `systems`, one that
  fits (`the systems do not fit: ...`). Another part is refused (`... is
  no fastener`).
- **The size.** `part.config` names the row. Left out, a wood fastener at
  a junction is sized from the junction's members as `build_connect`
  sizes it (once per junction); one without a junction (a hanger's
  screws) and a connector's fastener take the source's default row.
- **The warnings** of each wood fastener at its junction for the new
  size, as `build_connect` gives them (embedment, edges, the member's
  end, through), numbered by the fastener's place at its junction.
- **Clear of each other.** A connector's fasteners move along elongated
  holes where the new size would touch another, in the same undo step
  ([Connector fasteners kept clear](#connector-fasteners-kept-clear)).
- The answer: `swapped` (the components), `count`, `designation`,
  `sizes` (`[{component, config, diameter, length}]`, the diameter and
  length a wood fastener's) and `warnings`; `clashes` and `notices` when
  a connector's fasteners still touch.

## Casework

A cabinet, a box or a drawer of wooden panels joined by Wood Joints, in
one command and one undo step (`core/model-api/src/casework.rs`; the
application's Casework in the Build
tab's Place group). The panels are ordinary features and bodies, so
everything else edits them as any other: each panel is a Box feature (a
new body named after the part), and the joints between them are
[Wood Joint](#wood-joint) features, which grow a panel into the other
part and cut the other part. The sizes are parameters of the casework's
own, in a parameter group (`Cabinet1`, `Box1`, `Drawer1`, the first base
whose parameters are free), and every panel's place and size and every
joint's depth are expressions of them: `set_parameter` of one (a wider
cabinet, thicker panels) moves and sizes the panels and their joints
again.

| Command | Fields | Result |
| --- | --- | --- |
| `add_casework` | `type` (`cabinet`, `box` or `drawer`), `width`, `depth`, `height` (outside; along x, y front to back, z), `thickness` (the panels'; default 18 mm a cabinet's, 10 mm a box's, 12 mm a drawer's), `joint_depth` (the dados', rabbets' and grooves'; default a third of the thickness), `name` (its component's; default `Cabinet`, `Box` or `Drawer`, made free with ` (2)`), `component` (default true: in a component of its own, placed in the active one; false: in the active component), `material` (every panel's, as `set_body_material` takes it: `plywood_birch`, `wood_oak`, `mdf_raw`, ...), and the type's fields below; each size a number in mm or an expression | `type`, `component`, `occurrence` (null without a component of its own), `name`, `group`, `parameters` (field: the parameter's name), `panels` (`[{name, feature, body}]`), `joints` (`[{feature, kind, panel, into}]`), `grooves` (`[{feature, name}]`), `pins` (a cabinet's shelf-pin pattern), `slides` (a drawer's slide planes), `features` (every feature made, in order); undo step `Casework Cabinet` (`Box`, `Drawer`) |

```json
{"cmd": "add_casework", "type": "cabinet", "width": 800, "depth": 300, "height": 1200,
 "shelves": 3, "material": "plywood_birch"}
{"cmd": "add_casework", "type": "box", "width": 200, "depth": 120, "height": 80,
 "corner": "box_joint", "lid": "sliding"}
{"cmd": "add_casework", "type": "drawer", "width": 400, "depth": 450, "height": 150,
 "corner": "dovetail_half_blind"}
```

The panels lie with the width along x, the depth along y (the front at
y = 0, the back at y = depth) and the height along z from z = 0, each a
Box on the XY plane or on a hidden construction plane offset from it by
the panel's height above it. Its body is named after the part (`Left
Side`, `Shelf 2`, `Lid`; in the active component, a name taken there gets
` (2)`). A Wood Joint names the panel's end face by the Box's faces
(`side3` at its least x, `side1` at its most x).

- **Cabinet**: the sides the whole height and depth; the bottom and the
  top between them, each end in a `rabbet` at the sides' ends; `shelves`
  (default 2, at most 50) spaced evenly between them; a back. Fields:
  `shelves`; `shelf_joint`: `dado` (default: fixed shelves, each end in a
  `dado` across the side) or `pins` (loose shelves 1 mm shorter at each
  end and 1 mm shallower, on pins in System 32 rows: 5 mm holes two
  thirds of the thickness deep in each side's inside face, 37 mm from the
  front and from the back's inside, 32 mm apart from 64 mm above the
  bottom up to 64 mm below the top: a cylinder cut into each side on a
  hidden plane at its inside face, both patterned up the sides and to the
  back row by a rectangular pattern whose count is
  `floor((height - 2 thickness - 128 mm) / 32 mm) + 1`); `back`: `rabbet`
  (default: a back `back_thickness` thick, default 6 mm, the whole height
  between the sides, each end in a `rabbet` at the sides' back edges; the
  bottom, the top and the shelves stop in front of it) or `none`;
  `doors`: 0 (default), 1 or 2 panels the panels' thickness over the
  front (in front of y = 0), `door_gap` (default 2 mm) round each. `hinges`:
  a library hinge on each door ([Hinges and drawer slides](#hinges-and-drawer-slides)). `drawers` (instead of shelves and doors): drawers
  stacked in the opening ([A cabinet's drawers](#a-cabinets-drawers)).
- **Box**: the sides the whole depth and height; the front and the back
  between them, their ends joined to the sides by `corner`: `box_joint`
  (default), `dovetail_through`, `dovetail_half_blind`, `rabbet` (both
  the joint depth into the sides) or `butt` (not cut); the bottom
  (`bottom_thickness`, default 6 mm) held all round: `bottom` `groove`
  (default; `bottom_offset` above the bottom edge, default half the
  thickness) or `rabbet` (flush with the bottom edge, the rabbet open
  below). A panel held on all four edges is drawn at its size in its
  grooves, the joint depth into each wall, and its grooves are one Box cut
  into the walls: the panel grown by the Wood Joints' clearance (0.1 mm)
  on every side, so that the grooves run round the corners. `lid`: `none`
  (default), `lift_off` or `hinged` (a panel the box's width and depth on
  its top, `lid_thickness` thick, default the panels' thickness; hinges
  are not placed), or `sliding`: a lid `lid_thickness` thick (default
  6 mm) `lid_offset` below the top edge (default half the thickness), in
  grooves of the sides and the back the joint depth deep, which run on
  out of the front; the front is lower by the lid's place, so that the lid
  slides out over it.
- **Drawer**: a box without a lid, with the box's `corner`, `bottom`,
  `bottom_thickness` and `bottom_offset`, and a `Drawer Front`:
  `front_thickness` (default the panels') in front of the box, reaching
  `front_overlay` (default 10 mm) past it on each side, at the top and the
  bottom. The slides' places: `slide_clearance` (default 12.7 mm) on each
  side, two construction planes at the slides' outer faces (x =
  -clearance and width + clearance); `slides`: a library slide on each
  side ([Hinges and drawer slides](#hinges-and-drawer-slides)).

**Refused, in words**, and then nothing stays (no component, parameter,
feature or undo step): a field the type does not use ("a box does not use
the field shelves"; a cabinet without a back and `back_thickness`, without
doors or drawers and `door_gap`, a box without a lid and `lid_thickness`, a lid that
does not slide and `lid_offset`, a bottom in a rabbet and `bottom_offset`),
more than two doors or 50 shelves, and sizes that do not hold the panels,
checked on the parameters' values: a size not greater than zero, joints as
deep as the panels are thick ("the joints must be shallower than the
panels are thick"), a cabinet not wider than its two sides ("the cabinet
must be wider than its two sides are thick") or too low for its top,
bottom and shelves, a back as deep as the cabinet, doors' gaps wider or
higher than the cabinet, a cabinet too low or too shallow for rows of
shelf pins, a box or drawer not wider (deeper) than its sides (front and
back), a bottom's groove not above the bottom edge, a lid's groove not
below the top edge, a sliding lid that meets the bottom ("the sliding
lid's groove meets the bottom: make the box higher"), a negative door
gap, overlay or slide clearance. A panel, joint or groove the geometry
kernel cannot make refuses the command with the feature's own words ("a
joint of the casework could not be made: ...").

Code: `core/model-api/src/casework.rs` (`AddCasework::plan`: the
parameters, the checks, the panels, joints, grooves, pin rows and slide
planes; `add`: the features); MCP schema `core/mcp/src/schemas/casework.rs`;
the application's command `app/commands/CaseworkCommand.cpp`. Tests:
`casework.rs`'s unit tests (each type's panels, their expressions, joints
and grooves, the refusals of fields), `core/model-tests/parts/src/casework_tests.rs`
(refusals that leave nothing, with the mock kernel), the CLI test
`casework` (`tools/cli/tests/casework.json`: a cabinet with a shelf in
dados and a back in rabbets with exact volumes, made wider by its
parameter; a box with rabbeted corners, its bottom in a groove and a
sliding lid; one undo), the Linux UI test `tools/ui-casework-test.sh`.

### A cabinet's drawers

`add_casework`'s cabinet takes `drawers` (0 by default, at most 20),
drawers stacked in its opening instead of shelves and doors:

```json
{"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 500, "height": 720, "drawers": 2}
```

- **The boxes.** Each drawer is a Drawer's box (its two sides, front,
  back and bottom, 12 mm, the corners in box joints, the bottom in a
  groove 6 mm thick and half the thickness above the bottom edge) with
  parameters of its own, `<base>_Drawer<i>_Width` and so on, which follow
  the cabinet's: as wide as between the sides less `slide_clearance`
  (default 12.7 mm, a parameter `<base>_SlideClearance`) on each side,
  10 mm shallower than the inside in front of the back, and 10 mm lower
  than its share of the height between the bottom and the top, 5 mm
  above that share's bottom; drawer 1 lowest. The bodies are named
  `Drawer 1 Left Side`, `Drawer 1 Bottom` and so on.
- **The faces.** A front over the cabinet's face for each drawer (`Drawer
  1 Face`), as thick as the drawer's panels, in front of y = 0, `door_gap`
  (default 2 mm) round each as round doors: the width less two gaps, the
  height less one gap more than drawers, shared.
- **Parametric.** Changing the cabinet's size or the slide room sizes and
  moves every drawer and its joints again. The drawers' own parameters
  are not listed under the result's `parameters` (they follow the
  cabinet's).
- **Refused, in words:** drawers with doors ("a cabinet has doors or
  drawers in front, not both") or shelves ("a cabinet's drawers fill it:
  it has no shelves"), `slide_clearance` without drawers, more than 20
  drawers, a negative gap or slide room, and drawers too low or narrow
  for their boxes (a Drawer's own checks: "the drawer is too low for its
  bottom").

Hinges and drawer slides from a library: `hinges` and `slides`
([Hinges and drawer slides](#hinges-and-drawer-slides)).

The application's Casework panel has **Drawers** for a cabinet
(app/COMMANDS.md, *Casework*). Code: `core/model-api/src/casework.rs`
(`cabinet_drawers`). Tests: the unit tests there (a cabinet's drawers'
panels, joints, cuts and expressions; the refusals),
`core/model-tests/parts/src/casework_tests.rs` (refusals that leave
nothing), `cli.casework` (a cabinet with two drawers: 23 bodies, the
faces', bottoms' and a side's boxes, one undo step).

### Hinges and drawer slides

`add_casework` takes `hinges` and `slides`, each a library part as
`insert_component`'s `library` (`{id, url, rev, component, config}`,
[Library parts](linked-designs.md#library-parts)):

| Field | Type | Where the parts go |
| --- | --- | --- |
| `hinges` | a cabinet with `doors` | each door's back (y = 0), the cup's centre 22.5 mm in from its hinged edge (a single door and the left one on the left, the right one on the right), the first and the last hinge 100 mm from its bottom and top, the others evenly between; two hinges up to 900 mm of door, three up to 1500 mm, four above (counted from the door's height when the casework is made) |
| `slides` | a cabinet with `drawers`, a drawer | a pair for each drawer at its front (y = 0) and halfway up its box: a cabinet's on its sides' inside faces, a drawer's on its slides' planes (`slide_clearance` out from its sides) |

Each place is a joint origin of the casework (named after it: `Left Door
Hinge 1`, `Drawer 2 Right Slide`) on a construction point where three
planes meet: the origin planes, or hidden planes offset from them by the
casework's parameters, so that the places follow its sizes. Its axes are
fixed: a hinge's z out of the door's back (+y), its x towards the side
the door hinges on; a slide's z towards the side it mounts on (+x on the
left, -x on the right), its x along the slide to the back (+y). The part
is inserted with `mount` onto each place by its first mount frame
([Mount frames](linked-designs.md#mount-frames)), in the active component,
joined to the casework's occurrence: its joint keeps it on its place when
a parameter of the casework moves it. Mated frames face each other, so a
hinge's frame has its z into the door (the cup's centre on the door's
back, x along the arm) and a slide's its z towards the cabinet's side
(the cabinet member's outer face at its front end, x along the slide),
as the generic parts of MitCad's component library have them
(`tools/libraries/profiles/cabinet-hardware.json`: the concealed hinge's
frame `door`, the ball-bearing slide's `side`, 22.5 mm up, halfway up its
45 mm; a left slide is the right one turned about its length, upside
down). The result adds `hardware`: `[{kind (hinge, slide), place, frame
(the joint origin), component, occurrence, name, joint}]`. Everything is
one undo step with the casework.

Refused in words, and then nothing stays: `hinges` on a cabinet without
doors ("a cabinet without doors does not use the field hinges"), `slides`
on a cabinet without drawers, either on a type that does not use it ("a
box does not use the field hinges"), a value that is no library part
("the field slides names a library's part: its library id, url and
component"), doors too low for two hinges 100 mm from their ends ("the
doors are too low for their hinges"), and a part that cannot be placed:
not in the libraries here, or without a frame that fits ("the casework's
hinges could not be placed: ..." with the insert's words).

Code: `core/model-api/src/casework/hardware.rs` (`hinge_count`,
`hinge_places`, `slide_pair`, `place`), `casework.rs` (`Plan::doors`,
`Plan::slide_places`); the application's Casework panel (app/COMMANDS.md,
"Casework's hinges and drawer slides, shop drawings and nested panels").
Tests: `hardware.rs`'s unit tests, `core/model-tests/parts/src/casework_tests.rs`
(`a_cabinets_doors_get_their_hinges_by_the_hinges_mount_frame`,
`a_drawers_slides_go_on_both_sides_by_the_slides_mount_frame`; a library
in memory).

## Panel joints

A dado, a rabbet or a tongue and groove between BUILD parts of two
components (`core/model-build/src/panel_joint.rs`):
where a BUILD panel's edge lies on another BUILD part's face, the other
part loses the joint's cut and the panel's size grows by the joint's
depth, as Panel sizes a sheet into a frame's slots, so that the part in
the joint is part of the panel's size (its width or height, the cut list
and the bill of materials say it). A [Wood Joint](#wood-joint) feature
joins bodies of one component; this command joins parts placed by the
Build tab, which are components of their own. The application's Wood
Joint command sends it for these three types when its end face is a
BUILD panel's and its other part a BUILD part in another occurrence
(other members in two occurrences get a `wood_joint` feature).

| Command | Fields | Result |
| --- | --- | --- |
| `build_panel_joint` | `panel` (the panel whose edge goes into the joint: a BUILD panel, uid or name), `into` (the part it goes into: any BUILD part made from a library part), `kind` (`dado`, `rabbet` or `tongue_and_groove`), `depth` (mm, greater than 0), `thickness` (a tongue's, needed for and only for `tongue_and_groove`), `offset_thickness` (the tongue's middle from the panel's middle, across it; default 0), `clearance` (per side, default 0.1 mm) | `kind`, `panel`, `into`, `parameter` (the panel's size that grew: its width or height parameter), `size` (its new value), `depth`, `cut` (`{kind, size, depth}`: the other part's cut, `size` along the edge, across the panel and into the part), `shoulders` (a tongue's cuts in the panel, likewise), `features` (the two derived parts changed); undo step `Wood Joint Dado` (`Rabbet`, `Tongue and Groove`) |

```json
{"cmd": "build_panel_joint", "panel": "C4", "into": "C3", "kind": "dado", "depth": 6}
{"cmd": "build_panel_joint", "panel": "C5", "into": "C3", "kind": "tongue_and_groove", "depth": 8,
 "thickness": 6, "clearance": 0.2}
```

- **Where they meet.** The panel's sides along its width and height (its
  design's x and y; its thickness is z) are tried: the one whose plane
  lies on the other part's face within 0.01 mm (the import's geometric
  tolerance), with the parts overlapping across it, is the edge. The
  other part's box must have an axis along the edge's normal (the parts
  meet square).
- **The cut** is a box in the other part's derived part's `cuts`
  ([Joinery](#joinery)), kind `dado`, `rabbet` or `groove`,
  `with` the panel and `depth` the depth asked for: along the edge the
  panel's extent, across the panel its thickness (a groove: the tongue's),
  both grown by the clearance on each side, and into the part the depth
  and the clearance, starting 1 mm outside its face. Where the cut reaches
  within 0.01 mm of the other part's edge, or past it, it runs on 1 mm past
  the edge: a panel flush with the other part's end leaves the cut open
  there. A rabbet must be so: the panel's face flush with the other part's
  edge (or past it); a dado may be anywhere on the face.
- **The panel grows.** The size along the edge's normal (the panel's
  `panel.width` parameter along x, `panel.height` along y) grows by the
  depth: its value in the derived part (a number plus the depth, an
  expression `<expression> + <depth>`), or, when a bound length sets it
  (a slot panel's), that bound's `add`, so that it keeps following its
  frame. The panel moves along the normal so that only its edge in the
  joint moves (the move found from its design's box at the old and new
  size; a design drawn from its corner moves when it grows at the other
  end, a centred one by half): its placing joint's override gets the
  `shift`, and the panel's earlier cuts move back by as much, so that
  they stay where they were. A second joint at the panel's other edge
  grows it again and keeps the first one's cut and edge where they are.
- **A tongue** (`tongue_and_groove`): `thickness` thick, its middle
  `offset_thickness` from the panel's middle across it; the panel loses
  the shoulders beside it, from its old edge to the new one and 1 mm past
  it, as cuts of kind `tongue` in its own derived part (a shoulder of no
  thickness, a tongue flush with a face, is left out).
- **Once, where the parts are.** The cuts and the growth are made where
  the parts are when the command runs, as a sheet on a face is sized
  ([Sheets on a face](#sheets-on-a-face)): moving either part
  later does not follow. `build_remove` of either part takes the cuts
  `with` it out of the other one; the panel keeps its size.
- **Refused, in words**, nothing changed: the same part twice ("the joint
  needs two different parts"); a panel that is no BUILD panel placed as
  Panel places one (rigid on its frame, not flipped or turned: "the panel
  is not placed as Panel places one: it cannot grow into the joint"); a
  part not made from a library part; a depth not greater than zero, a
  negative clearance; a field the kind does not use ("this kind of joint
  does not use the field thickness") or a thickness left out; an edge
  that does not meet the other part ("the panel's edge does not meet the
  other part: place the edge on the other part's face"); parts that do
  not meet square; a joint as deep as the other part is thick ("the joint
  (18.1 mm deep with the clearance) goes through the other part (18 mm
  thick)"); a fixed size along the joint ("the panel's height is fixed:
  it cannot grow into the joint"); a rabbet not at the other part's edge
  ("a rabbet is cut at the other part's edge: the panel's face must be
  flush with that edge"); a tongue as thick as the panel or thicker ("the
  tongue (18 mm) must be thinner than the panel (18 mm)") or past its
  face.

Code: `core/model-build/src/panel_joint.rs`; the application's route in
`app/commands/WoodJointCommands.cpp` (`panelJointBuild`; the command
framework's `CommandDef::modelCommandWhen`). Tests:
`core/model-tests/build-timber/src/panel_joint_tests.rs` (mock kernel: a
sheet standing on a joist's side under a sheet on the joists' tops, a
dado and a tongue and groove, the boxes of the cuts and of the grown
panel, one undo step, the refusals).

The test on the geometry kernel:
`cli.build_panel_joint` (`tools/cli/tests/build_panel_joint.json`,
opened on `tools/cli/tests/build_panels.mitcad`, a synthetic 48 x 148
board and plywood sheet) places three joists, a sheet on their tops and
a sheet on the middle one's side, and checks the design's total volume
exactly after a dado (the standing sheet 6 mm higher, the lying one's
dado 18.2 x 6.1 x 2000), its undo, and a tongue and groove (the standing
sheet 8 mm higher less the shoulders, the groove 6.4 x 8.2 x 2000); a
rabbet away from the lying sheet's edge is refused. A rabbet that is made:
`core/model-tests/build-timber/src/panel_joint_tests.rs`
(`a_panel_flush_with_the_other_sheets_edge_goes_into_a_rabbet`): a sheet
laid on two joists' tops only (`faces`), so that its edge is flush with
the outer face of a sheet standing on a third joist's side; the standing
sheet grows by the depth and the lying sheet's rabbet runs on open past
its edge.

## Panels in the cut list and wood grain

The cut list lists BUILD panels as they are cut
(`core/model-build/src/wood_list.rs`): `build_cut_list` answers
`sheets`, one row per group of identical panels, and `sheet_totals`; the
panels are not among `other` (the parts list lists them).
The woods and wood-based panels themselves (species, plywood, MDF, their
densities and looks) are the material library's.

| Field of a `sheets` row | Value |
| --- | --- |
| `source`, `designation`, `supplier`, `part_number`, `config` | as a cut row's |
| `width`, `height`, `thickness` | mm: the panel's box along its design's x, y and z, so its size as cut, the parts in its joints included (a panel grown into a dado or with a tongue, [Panel joints](#panel-joints)) |
| `grain` | `width` or `height`: which way the grain runs; the part's own (`build_edit`'s `grain`), else along its longer side (its width on a tie) |
| `grain_set` | whether the grain is the part's own |
| `material` | `{species, product}` of its source's material |
| `machining` | its joinery as the cut rows' machining: `{kind, size, with, depth}` of the dados, rabbets and grooves cut into it and a tongue's shoulders (`tongue`) |
| `quantity`, `components` | as a cut row's |
| `area` | m², width × height over the quantity |
| `volume` | m³, width × height × thickness over the quantity |
| `board_feet` | the volume in board feet (144 cubic inches each, 423.776 per m³) |
| `mass` | each, kg: the material's density × its volume; null without a density |

Panels go in one row when their source, row, size, thickness, grain,
material and joinery are the same (sizes within a micrometre).
`sheet_totals` is `{area, volume, board_feet, mass}` over all rows (mass
over the rows with a density).

**Grain.** `build_edit` takes `grain` for a panel: `"width"` (along its
design's x) or `"height"` (y), kept in its component's BUILD record;
`null` (or an empty text) takes it back to along its longer side. Another
direction is refused ("the grain runs along the panel's width or
height"), and so is a part that is no panel ("only a panel has a grain
to set"). `build_parts` gives each part `grain`: `{along, set}` for a
panel, null for other parts. A timber member's grain runs along its
length.

The application's Cut List shows the rows in a table of their own,
**Panels** (Quantity, Panel, Width, Height, Thickness, Grain, Material,
Joinery, Area, Volume, Board Feet, Mass Each), copied and saved with the
other tables. Tests: `core/model-tests/build-timber/src/panel_joint_tests.rs`
(`the_cut_list_lists_the_panels_as_cut_with_their_grain`: a panel grown
into a dado listed at its grown size, its grain turned and back,
refusals), `cut_list_tests.rs` (a slot panel's row),
`planning_tests/wood_list.rs` (board feet, the default grain).

### A panel's grain in the view and edge banding


**A panel's grain in the view.** The `bodies` query gives a body of a
BUILD panel whose grain is set (`build_edit`'s `grain`) `grain`: the way
the grain runs as a unit vector in the body's coordinates, its design's
x `[1, 0, 0]` for `width`, y `[0, 1, 0]` for `height`
(`Document::body_grain`, `core/model/src/build/part_info.rs`). Other
bodies, and a panel whose grain runs along its longer side, have none,
unless the body has a grain direction of its own, which comes first
([A body's grain direction](#a-bodys-grain-direction)).
Textures laid along the grain (`projection` `grain`, [Built-in wood and
panel textures](app-and-agents.md#built-in-wood-and-panel-textures)) follow it by a
seventh rule (`appearance::grain_axes_along`,
`core/model-base/src/appearance/grain.rs`): on a face of such a body, u
and v come from the six rules, then where the body's direction seen in
the plane of u and v keeps at least 0.5 of its length (`GRAIN_ALONG`:
within 60° of the plane), u is that direction seen in the plane and v =
(u × v) × u, so the face is not mirrored. The faces across it (a panel's
end grain) keep u and v. A panel's big faces and the edges along the
grain then show it the way it is set, whatever their longest side. The
application follows the rule exactly (`app/render/GrainProjection.hpp`)
in the shaded view, the rendered view, Render Image, `mitcad-cli render`
and the web page's glTF; the USDZ export reads `body_grain` itself.

**Edge banding.** `build_edit` takes `edge_banding` for a panel:

```json
{"cmd": "build_edit", "component": "C5",
 "edge_banding": {"edges": ["width_2", "height_1", "height_2"], "thickness": 2}}
```

| Field | Value |
| --- | --- |
| `edges` | the banded edges: `width_1` and `width_2` along the panel's width (its design's x) at its lower and upper y, `height_1` and `height_2` along its height (y) at its lower and upper x; kept each once in this order |
| `thickness` | the band's thickness, mm, more than 0 and at most 10; 1 when left out |

`null`, or no edges, takes the banding off. It is kept in the
component's BUILD record (`edge_banding`, `EdgeBanding` in
`core/model/src/build/mod.rs`). Refused in words, nothing changed: an edge a panel
does not have ("an edge band goes on the panel's edges along its width or
its height"), a thickness out of range ("an edge band is more than 0 and
at most 10 mm thick"), a part that is no panel ("only a panel has edge
banding"). `build_parts` gives each part `edge_banding` (`{edges,
thickness}`, null without).

The panel as placed is its finished size, the bands included. The cut
list's `sheets` rows add:

| Field | Value |
| --- | --- |
| `edge_banding` | `{edges, thickness}`, null without |
| `cut_width`, `cut_height` | mm: the size to cut before banding, its width less the thickness for each banded edge along its height and its height less it for each along its width; its width and height without banding |
| `banding_length` | mm: the bands' length over the quantity, its width for each edge along its width and its height for each along its height |

Panels with different banding go in different rows. `sheet_totals` adds
`banding_length` over all rows. A `rough` size (`allowance`) starts from
`cut_width` and `cut_height`.

Code: `EdgeBandingInput`, `edge_banding_of` (`core/model-build/src/place.rs`),
`SheetRow` (`core/model-build/src/wood_list.rs`), `build_cut_list` and
`build_parts` (`core/model-api/src/build.rs`), the MCP schema
(`core/mcp/src/schemas/build.rs`). The application's side:
[app/COMMANDS.md](../../../../app/COMMANDS.md), "A panel's grain in the view,
its Grain and Edge Banding". Tests:
`core/model-tests/build-timber/src/panel_joint_tests.rs`
(`a_bodys_own_grain_comes_before_its_panels`,
`edge_banding_gives_the_size_to_cut_and_the_bands_length`),
`grain.rs`'s `a_panels_own_grain_runs_its_way_on_the_faces_along_it`,
`planning_tests/wood_list.rs`'s
`edge_banding_gives_the_size_to_cut_and_the_bands_length`,
`cli.build_panel_grain`, `app.unit`'s `grainProjectionTests`.

## A body's grain direction

The way a body's
wood grain runs is a body property, a **direction** in the body's own
coordinates (the component's coordinates its shape is modelled in), kept
as a unit vector (`BodyAttributes::grain`, as a print orientation's
direction: no negative zeros). Without one, textures laid along the grain
run along each face's longest side, or along a Build panel's own Grain
([A panel's grain in the view and edge banding](#a-panels-grain-in-the-view-and-edge-banding)).

| Command | Fields | Result |
|---|---|---|
| `set_body_grain` | `uid` (body), `along` ([x, y, z], any length, in the body's own coordinates); without `along` it is cleared | `grain`: the body's own direction after it (null when cleared); undo step `Set Grain Direction of Body1` / `Clear Grain Direction of Body1` unless nothing changes; it recomputes nothing |

```json
{"cmd": "set_body_grain", "uid": "F2.b0", "along": [0, 300, 0]}
→ {"grain": [0.0, 1.0, 0.0]}
{"cmd": "set_body_grain", "uid": "F2.b0"}
→ {"grain": null}
```

- **Refused**: a body that is not there at the marker (`body F9.b0 does
  not exist at the timeline marker`) and a direction without a length
  (`the grain direction must have a length`); nothing changes.
- **A copy, not a link**: the direction is a number kept with the body.
  The application turns a picked edge or axis into it when the tool's OK
  is pressed; a later change or delete of that edge or axis does not move
  it.
- **It follows the body**: a Move/Copy, an Align or a body transfer that
  turns the body turns it too, so that it stays along the same edge
  ([Directions of a moved
  body](solid-features.md#directions-of-a-moved-body)).
  `along` and `grain` are the direction on the body as it lies at the
  marker.
- **Which grain counts**: `Document::body_grain` gives the body's own
  direction first, else its Build panel's Grain (`width` along its
  design's x, `height` along its y), else none. The `bodies` query gives
  it as `grain`, with `"grain_own": true` when it is the body's
  own; a Build panel's body has `"build_panel": true` (its Grain is set
  in its own panel, which also drives the cut list and Nest Parts: those
  keep the panel's Grain). The views, the renders and the exports lay
  textures along the grain by it with no change of their own (the
  seventh rule of `appearance::grain_axes_along`: the faces within 60° of
  it take it, the faces across it keep their own rule as end grain);
  the USDZ export reads `body_grain` itself.
- **The design file** keeps it with the body as `"grain": [x, y, z]`
  (left out without one), as the body lay before the features that move it;
  a file with a direction without a length is
  not read. The comparison of versions lists it with the body. A body with one is not
  made a repeated component's copy (`repeated_parts.rs`), as a body with
  a print orientation is not.
- **Linked designs** bring their bodies' grain directions, turned as the
  bodies are turned on their way into the design, and follow them when the
  link is read again; one set or cleared on the linked body by hand stays
  ([Materials of inserted
  components](linked-designs.md#materials-of-inserted-components)). A copy
  keeps them as its own.

The application: the Appearance tool's **Grain** and **Grain Direction**
rows ([app/COMMANDS.md](../../../../app/COMMANDS.md), *Appearance tool:
grain direction*) send it in the tool's one undo step; the Browser's
tooltip of a body with one says *Grain along a chosen direction*. MCP:
`set_body_grain`.

Tests: `core/model-tests/build-timber/src/panel_joint_tests.rs`
(`set_body_grain_sets_clears_saves_and_undoes`,
`a_bodys_own_grain_comes_before_its_panels`),
`tools/ui-appearance-grain-test.sh` (the shared script
`tools/ui-scripts/appearance-grain.mitcad-ui`).

## Wood Joint

A `wood_joint` feature (`core/model/src/features/wood_joint.rs`) is a
woodworking joint between
two parts, built on [Mortise and Tenon](#mortise-and-tenon)'s model: a
planar end face (`face`) of the first part (`body`) meets the second part
(`other`); what grows out of the end face, or loose pieces set into both
parts, goes into the other part, which loses it grown by `clearance`
(default 0.1 mm per side), as a mortise is the tenon grown by it. It is
not an assembly joint (`joint`). The application's command is Wood Joint in
the Build tab's Connect group, whose Type also offers Mortise and Tenon
and Dogbone (their own features; [app/COMMANDS.md](../../../../app/COMMANDS-2.md#notes-on-particular-commands)).

```json
{"type": "wood_joint", "kind": "dado", "body": "F1.b0", "face": "F1:side1", "other": "F2.b0",
 "depth": 6}
{"type": "wood_joint", "kind": "tongue_and_groove", "body": "F4.b0", "face": "F4:side1",
 "other": "F5.b0", "depth": 10, "thickness": 8, "offset_thickness": 2}
{"type": "wood_joint", "kind": "box_joint", "body": "F10.b0", "face": "F10:side1",
 "other": "F11.b0", "count": 5, "flip": true}
{"type": "wood_joint", "kind": "dowel", "body": "F16.b0", "face": "F16:side1",
 "other": "F17.b0", "diameter": 8, "depth": 20, "count": 3, "start_offset": 5, "end_offset": 5}
```

The end face's axes are Mortise and Tenon's: its **length** along the
face's longest straight edge (pointing along its largest component's
positive direction), its **thickness** across it (normal × length), and
its outward normal into the other part. Lengths are in millimetres.

| `kind` | Needs | May have | What it makes |
| --- | --- | --- | --- |
| `dado` | `depth` | | the whole end face grows `depth` into the other part, which loses a housing |
| `rabbet` | `depth` | | the same, at the other part's end, where the housing is open |
| `tongue_and_groove` | `depth`, `thickness` | `offset_thickness` | a tongue along the whole length, `thickness` thick, its middle `offset_thickness` from the face's; the other part loses the groove |
| `bridle` | `thickness` | `offset_thickness` | the same tongue through the other part (to where its material ends last along the tongue's middle): an open slot |
| `box_joint` | | `count`, `flip` | the length divided into `count` fingers (both parts' together; default the odd count nearest the length over the thickness, at least 3, the larger on a tie); the first part takes those at even places from the start (with `flip` at odd places), the whole thickness, through the other part |
| `loose_tenon` | `depth`, `width`, `thickness` | `body_depth`, `offset_width`, `offset_thickness`, `count`, `start_offset`, `end_offset` | `count` (default 1) separate tenons `width` x `thickness` |
| `dowel` | `depth`, `diameter` | the same | `count` (default 1) separate round dowels |
| `dovetail_through` | | `count`, `width`, `angle` | `count` tails (default one for about each three times the thickness along the length, at least 1) evenly along the length, each `width` wide at the end face (default half their spacing) and wider by the slope on each side towards its tip (`angle`, default a slope of 1 in 8, at most 30°), the whole thickness across, through the other part |
| `dovetail_half_blind` | `depth` | `count`, `width`, `angle` | the same tails `depth` into the other part, their sockets' bottoms inside it |
| `dovetail_sliding` | `depth`, `thickness` | `offset_thickness`, `angle` | a dovetail tongue the whole length, `thickness` at the end face, widening by the slope on each side, `depth` into the other part, which loses its groove |
| `half_lap` | | `thickness`, `flip` | the half of the end at the side at +thickness (with `flip` at the other side; `thickness` of it instead of half), the whole length, through the other part, which loses it |
| `cross_lap` | | `flip` | `face` is a side of the first part that the other part crosses square; where it crosses, the first part loses the half of the overlap away from `face` and the other part the half towards it (with `flip` the other way round) |
| `biscuit` | `depth` | `thickness`, `diameter`, `offset_width`, `offset_thickness`, `count`, `start_offset`, `end_offset` | `count` (default 1) lens-shaped plates `thickness` thick (default 4) of a blade of `diameter` (default 100), `depth` into each part, spaced as loose pieces; each a new body |
| `miter_spline` | `depth`, `thickness` | `body_depth`, `width`, `offset_width`, `offset_thickness` | `face` is the first part's miter face; a loose strip `thickness` thick and `width` long (default the whole face) in grooves of both parts, `depth` into the other and `body_depth` (default `depth`) into the first; a new body |
| `miter_key` | `depth`, `thickness` | `offset_thickness`, `count`, `start_offset`, `end_offset`, `flip` | `face` is the first part's miter face; keys `thickness` thick at the miter's outer corner (the end of its length away from where the parts lie; with `flip` the other end), reaching `depth` in along the miter, spaced across the face as loose pieces are along it, each trimmed to the two parts' material and a new body |
| `pocket_hole` | `depth` | `body_depth`, `diameter`, `pilot_diameter`, `angle`, `offset_width`, `offset_thickness`, `count`, `start_offset`, `end_offset`, `flip` | holes spaced as loose pieces, each leaving the end face at its middle across and running back at `angle` (default 15°, at most 60°) to the first part's side at +thickness (with `flip` the other side): a pilot of `pilot_diameter` (default 3.5) `body_depth` (default 10) long, then a bore of `diameter` (default 9.5) out of the side; the pilot goes on `depth` into the other part (the screw's); no clearance |
| `scarf` | `depth` | `flip` | the first part grows a wedge the whole length, its whole thickness at the end face down to nothing `depth` along, sloping from the side at -thickness to the side at +thickness (with `flip` the other way); the other part loses it |

- **Whole-face kinds** (dado, rabbet, tongue and groove, bridle, box
  joint, the dovetails, half lap and scarf) need a rectangular end face
  (only straight edges, each on a side of the face's extent), as a
  panel's or a board's end is.
- **Through and half-blind dovetails** sit at a corner as a box joint's
  fingers do (the end face on the other part's side, at its end): the
  sockets are wider than the tails by the clearance on each side along
  the length, and snug across; the other part's pins are what stays
  between them. A through dovetail's length is where the other part ends
  along the line out of the end face's middle.
- **Sliding dovetails, scarfs and laps:** a sliding dovetail's groove and
  a scarf's cut are the clearance larger across and longer by it at both
  ends of the length (a scarf's sloped face moved the clearance away
  across itself); a half lap's notch is wider by it along the length and
  snug across. The sliding dovetail's groove is routed as Router Edge
  routes a path, each end stopped with the dovetail bit's round (section
  *Router Edge's round inside corners, profiles drawn in a sketch and
  library bits*).
- **A cross lap** measures where the other part crosses along the
  face's length at both edges and the middle of the face (they must
  agree within 0.001 mm: the parts cross square), and the overlap's
  height along the face's normal; each notch is wider than the other part
  by the clearance on each side.
- **Biscuits, miter splines and keys** are cut into both parts by one
  slot each (thicker by the clearance on each side and reaching it
  farther); a key is trimmed to the material of the two parts as they
  were (so that a key at a corner is the triangle the corner leaves).
- **Pocket holes** cut the pilot and bore from the first part and the
  pilot's run into the other part; the screws themselves are not made.
- **The holes** are the pieces grown by the clearance on every side and
  past their ends; a box joint's slots only along the length, so that the
  fingers fill them across the thickness (the other part's fingers are
  what stays between the slots). A through joint's holes run on 1 mm past
  the other part.
- **What grows** out of the end face starts a little inside its part (5 %
  of its length, 0.001 to 0.5 mm) and joins it: the panel or board is
  longer by the joint, as a dado's depth or a tenon's length.
- **Loose pieces** (loose tenon, dowel) go `depth` into the other part
  and `body_depth` (default `depth`) back into the first; one hole
  through both parts cuts each, and each piece is a new body of the
  feature. One piece sits at the face's middle moved by `offset_width`
  along the length and `offset_thickness` across it; `count` from 1 to
  100 spaces them evenly along the length, the first one's side
  `start_offset` from the face's start, the last one's `end_offset` from
  its end (default 0), as Mortise and Tenon's tenons (`offset_width` is
  not used then).

Both parts keep their ids and names; a piece a hole splits off becomes a
body of the feature, as a cut's pieces do. The input shapes are not
modified, and an edit of any value builds the joint again. The feature's
tool (for previews) is the holes. The parts may be timber members placed
as components of their own (`body_occurrence`, `other_occurrence`;
[Wood joints between placed members](#wood-joints-between-placed-members)).

**Face names:** what grows, or loose piece `k` (from 0, from the start),
has the curves `20 k + 1` on: `side(c1)` … `side(c4)` counter-clockwise
from the side along the length at minus half the thickness (a dowel's
cylinder `side(c1)`); its hole `20 k + 11` on (`side(c11)` …).

**Refused, in words:** a size the kind needs left out ("the joint needs a
depth") or a field it does not use ("this kind of joint does not use the
field depth"); the same part twice ("the joint needs two different
parts"); sizes not greater than zero, negative offsets or clearance, a
count that is no whole number from 1 (a box joint: 2) to 100 (a box
joint: 1000); an end face that is not planar, or not a rectangle where
the kind takes the whole face ("this kind of joint needs a rectangular
end face"); a tongue thicker than the face ("the tongue (24 mm) is
thicker than the end face (20 mm)"); pieces past the face's edge ("the
joint's offset takes it past the end face's edge (by 5 mm)") or whose
holes overlap; box joint fingers not wider than twice the clearance; a
joint that does not reach the other part ("the joint does not reach the
other part"); for the shaped kinds also dovetails whose wide ends
leave no pins ("the dovetails' wide ends (30.2 mm with the clearance)
leave no pins between them (30 mm apart)"), a dovetail angle outside 0
to 30° or a pocket hole's outside 0 to 60°, a lap or spline thicker than
the face, parts of a cross lap that do not cross square ("the parts of a
cross lap must cross at right angles"), a biscuit as deep as the blade's
radius, miter keys reaching past the miter or whose kerfs overlap, a
pocket hole's pilot as wide as its bore or running past the part's side
("the pocket hole's pilot (40 mm) must end before the hole reaches the
part's side (38.637 mm along it)").

Code: `core/model/src/features/wood_joint.rs` (the shared pieces in
`mortise_tenon.rs`: `EndFace`, `rectangle`, `extrude`,
`through_length`), `app/commands/WoodJointCommands.cpp`. Tests:
`core.model` (`wood_joint.rs`'s unit tests: the placement of each kind,
the rectangle check, the fields per kind), `core/model-tests/parts`
(`wood_joint_tests.rs`: what reaches the kernel, new bodies, refusals,
an edit), `cli.wood_joint` (volumes of a dado edited deeper, a tongue
and groove, a bridle, a box joint, a loose tenon and dowels; refusals).
The shaped kinds (dovetails, cross lap, biscuit, miter key, pocket hole,
scarf) are built in `wood_joint/shapes.rs` from prisms of their own
(profiles across the end face or along it, extruded along it or across
it); their tests: the unit tests there, `wood_joint_tests.rs`'s shaped
cases and `cli.wood_joint_shapes` (analytic volumes of every second-round
kind; refusals). Their faces: a tail, tongue, wedge or piece `k` has the
curves `20 k + 1` on, its socket, groove or slot `20 k + 11` on, a cross
lap's notch in the first part `c31` …, a pocket hole's pilot `c(20 k +
11)` and bore `c(20 k + 12)`.

## Mortise and Tenon

A `mortise_tenon` feature (`core/model/src/features/mortise_tenon.rs`)
grows a tenon out of a
planar end face of one body and cuts its mortise into another body where
the tenon reaches. The application's command is Mortise and Tenon in
SOLID > MODIFY ([app/COMMANDS.md](../../../../app/COMMANDS-2.md#notes-on-particular-commands)).

```json
{"type": "mortise_tenon", "body": "F1.b0", "face": "F1:side1", "mortise_body": "F2.b0",
 "width": 40, "thickness": 8, "length": 25, "offset_width": 5, "offset_thickness": -2,
 "turned": true, "clearance": 0.1, "corners": "rounded", "tool_diameter": 6}
{"type": "mortise_tenon", "body": "F4.b0", "face": "F4:side1", "mortise_body": "F5.b0",
 "width": 40, "thickness": 8, "through": true}
{"type": "mortise_tenon", "body": "F7.b0", "face": "F7:side1", "mortise_body": "F8.b0",
 "width": 10, "thickness": 8, "length": 25, "count": 3, "start_offset": 5, "end_offset": 5}
```

- **The tenon** is a rectangle `width` x `thickness` on `face` (planar)
  of `body`, grown `length` along the face's outward normal; with
  `through` (and no `length`) up to where the mortise body's material
  ends last along the line out of the tenon's middle: flush with the
  mortise body's far face. Its width runs along the face's longest
  straight edge (across the normal; the face's normal × X, or × Y for a
  normal near X, when the face has no straight edge), turned to point
  along its largest component's positive direction; with `turned` the
  width runs across that edge. The thickness runs along normal × width.
- **Its place:** the middle of the face's extent along those two axes
  (the face's edges projected on them), moved by `offset_width` and
  `offset_thickness` (default 0: centred). What the face leaves round the
  tenon are the shoulders.
- **The mortise** is the tenon grown by `clearance` (default 0.1 mm) on
  every side and past the tenon's tip: `width + 2 clearance` x
  `thickness + 2 clearance`, `length + clearance` deep from the end
  face's plane (a through mortise runs on 1 mm past the mortise body, so
  that its end lies on none of the body's faces). Its volume in the body
  is therefore the tenon's plus the clearance's.
- **Corners:** `square` (default) or `rounded`: the mortise's corners
  round by `tool_diameter` / 2, as the cutter leaves them, and the
  tenon's four edges along its length round by that radius less the
  clearance (square when the clearance is as large), so that the mortise
  is the tenon grown by the clearance there too. `cutter` is the tool the
  diameter was taken from, for the panel only ([a feature's
  cutter](manufacturing.md#a-features-cutter)).

The tenon starts a little inside its body (5 % of its length, 0.001 to
0.5 mm) and joins it; the mortise cuts the other body (a piece a mortise
splits off becomes a body of the feature, as a cut's pieces do). Both
bodies keep their ids and names; the input shapes are not modified, and
an edit of any value builds both again. The feature's tool (for
previews) is the mortise.

**Several tenons**: `count` (unitless, a whole number from
1 to 100; default 1) tenons, each with its mortise, in the one feature.
They are spaced evenly along the face's long direction (its longest
straight edge as above, pointing along its largest component's positive
direction, whether or not `turned`): the first tenon's side lies
`start_offset` from the face's end where that direction starts, the
last one's `end_offset` from the other end (both default 0, not
negative), with the same gap between each two. Width, thickness, length
(or `through`), clearance and corners apply to every tenon; the offset
along the long direction (`offset_width`, or `offset_thickness` when
`turned`) is not used then, the other one moves them all. At a count of
1 the start and end offsets are not used, and a definition without
`count` is the single tenon.
Through tenons each run to where the mortise body ends along their own
middle; tenons one after another of one length are extruded together
(one extrusion of their regions), and the extrusions of several lengths
make one compound tool. The feature's tool is the mortises.

Face names: the tenon's sides `side(c1)` … `side(c4)` counter-clockwise
from the side along the width at -thickness / 2 (rounded: the lines
`c1`, `c3`, `c5`, `c7` and the rounds `c2`, `c4`, `c6`, `c8`), its tip
`end(…)`; the mortise's walls `side(c11)` … `side(c14)` (`c11` … `c18`)
in the same order and its bottom `end(…)`. Of several tenons, tenon `k`
(from 0, the first at the start) has the same names with the curve
numbers raised by `20 k`: the second tenon `side(c21)` …, its mortise
`side(c31)` ….

Refused when the feature is added: the same body for both, a size not
above 0, a negative clearance, a blind tenon without `length`, rounded
corners without `tool_diameter` or with a tool not narrower than the
mortise (`the tool diameter (9 mm) must be smaller than the mortise's
thickness (8.2 mm)`). Refused when it is built, with the reason in the
timeline: an end face that is not planar, a tenon larger than the end
face (`the tenon (70 × 8 mm) is larger than the end face (60 × 20 mm)`),
one an offset takes past the face's edge (`… (shoulders 25, -5, 6, 6
mm)`), and a tenon that does not reach the mortise body (`the tenon does
not reach body F12.b0`: the blind mortise cuts nothing of it, or nothing
of a through tenon's mortise body lies ahead of the tenon's middle).
Of several tenons: a count that is not a whole number from 1 to 100 or
a negative start or end offset when the feature is added (`the count of
tenons must be a whole number from 1 to 100, got 2.5: use floor(…) or
round(…) for a whole number`, `the start offset must not be negative,
got -1`); when it is built, offsets that leave less than a tenon (`the
start and end offsets (30 and 25 mm) leave less than a tenon's 10 mm of
the end face (60 mm)`), tenons that overlap or touch (`the 3 tenons
overlap: 20 mm along the face each, their middles 15 mm apart`) and
mortises that would (`the mortises of the 3 tenons overlap: 20.1 mm
along the face each with the clearance, their middles 20.05 mm apart`).

Uses only the existing `Kernel` methods (`face_plane`, `curves_of`,
`extrude_feature`, `boolean`, and `bounding_box` with
`segment_crossings` for a through tenon). Tests:
`core/model-tests/parts/src/mortise_tenon_tests.rs` (mock kernel),
`cli.mortise_tenon` (`tools/cli/tests/mortise_tenon.json`: OCCT volumes
of crossing boards, blind, through and rounded, edited, three tenons,
two through tenons of different lengths, refusals),
`tools/ui-mortise-tenon-test.sh`.

## Wood joints between placed members

A [Wood Joint](#wood-joint) or a [Mortise and Tenon](#mortise-and-tenon)
may join timber members placed as components of their own,
as Build places each member: a component with the member's body, placed
once. Each part is named by its body and, when the body is not one of the
feature's own component, by the occurrence path from the feature's
component to the body's (`"O1/O4"`):

| Feature | The first part's path | The second part's path |
| --- | --- | --- |
| `wood_joint` | `body_occurrence` (of `body`, whose end face `face` is) | `other_occurrence` (of `other`) |
| `mortise_tenon` | `body_occurrence` (of `body`, the tenon's) | `mortise_occurrence` (of `mortise_body`) |

```json
{"type": "wood_joint", "kind": "dado", "body": "F23.b0", "face": "F23:side1",
 "other": "F24.b0", "depth": 6, "body_occurrence": "O1", "other_occurrence": "O2"}
{"type": "mortise_tenon", "body": "F29.b0", "face": "F29:side1", "mortise_body": "F30.b0",
 "width": 40, "thickness": 8, "length": 25, "body_occurrence": "O5", "mortise_occurrence": "O6"}
```

Both paths are left out (empty) for bodies of the feature's own
component. The feature goes into a component that holds both
occurrences (the application puts it in the deepest one, the root for
members placed side by side there: `add_feature`'s `component`). It reads
each part in its component, moved into the feature's coordinates by the
placements on its path at the feature's point of the timeline, so the
joint is made where the design shows the members. What it makes of each
part (a grown end or tenon, a housing, groove, slot or mortise, the holes
of loose pieces, the pieces a cut splits off) is moved back into the
part's coordinates and stays in the part's component under the part's
ids; the members keep their components and placements, and nothing else
changes. Loose pieces (dowels, loose tenons, biscuits, splines, keys) are
bodies of the feature's component. An edit builds both members again,
and an undo takes the feature back in one step.

Each component on a path must be placed once and not be linked: the
feature changes the component's definition, which every placement would
show. Refused in words: "a part of the joint is in a component placed
more than once, and the joint would change every placement of it", "a
part of the joint is in a linked
component, which this design cannot change", and a path that no longer
leads to the body's component, "a part of the joint is no longer placed
where it was picked; pick it again". When an occurrence on a path moves
into another component inside the feature's component, the path follows
it; a copy of the occurrences with the feature names the copies.

Code: `core/model/src/features/mortise_tenon/placed.rs` (`part`,
`Part::settle`), the features' evaluations, `joints.rs`
(`referenced_occurrences`, `remap_occurrences`), `document/reparent.rs`,
`recompute/ahead.rs`; the application's `partsPlacement`
(`app/commands/CommandSupport.cpp`). Tests:
`core/model-tests/parts/src/wood_joint_tests.rs` (sibling members: a
dado changed in each component and coordinates, an edit and two undos, a
bridle, a loose tenon whose tenon is the root's, a mortise and tenon, a
member placed twice refused), `cli.wood_joint` (the volumes of a dado,
its edit, a bridle and a mortise and tenon between sibling members),
`cli.wood_joint_build` (members the
Build tab places, a rail's end face against a post's side,
the rail by two points or held by a joint on the post's mount; Pocket
Hole at the defaults and in inches, a dado and a mortise and tenon, the
far end face refused), `tools/ui-wood-joint-members-test.sh` (Dado
picked in two occurrences, an edit and undo, through the UI).

## Panelize

A feature that splits planar faces of a body off as panels of one
thickness, for cabinetry, with
`add_feature` and `edit_feature`, ordinary parameters, preview, Undo and
persistence. The definition is `core/model/src/features/panelize.rs`, what
the document adds (materials, components, names)
`core/model/src/document/panelize.rs`. It has no kernel family of its own:
each slab is the geometry kernel's extrusion of a body face
(`Kernel::extrude_face`) and booleans.

```json
{"type": "panelize", "body": "F1.b0", "faces": ["F1:side3", "F1:side1"], "thickness": "18 mm"}
{"type": "panelize", "body": "F1.b0", "faces": ["F1:top", "F1:bottom"], "thickness": "t",
 "result": "components", "remove_remainder": true}
```

- `body`, `faces`: planar faces of the body (a face that is not planar
  fails: `a face to panelize is not planar: panels are made of planar
  faces`, the face in its places), each listed once, at least one.
- `thickness` (a slot, mm, > 0; `the panel thickness must be greater than
  zero` otherwise): each face's slab is the face extruded this far into
  the body, intersected with it. Each slab is a body of its own,
  `<feature>.b<i>` for the i-th face; several solids of one slab are one
  body.
- What is left of the body (the slabs cut off) stays the body, with its
  id, so the next Panelize works on it: panels made in an earlier step run
  through the corners, and the order of the steps decides the joints.
  Nothing left removes the body.
- `split_remainder` (default false; the app's Panelize panel has it on for
  a new Panelize): each loose solid of what is left is a body, as the
  pieces of a cut are. One keeps the body's id and name; the others are new
  bodies `<feature>.b100000`, `<feature>.b100001` and so on, numbered clear
  of the panels, and have the body's material and appearance until they get
  their own. Later evaluations match the pieces with those before by volume
  and place, so that an edit of the faces or of an earlier feature keeps
  each piece's id and name. Left out, what is left stays one body in
  however many solids, as a Panelize saved without the field has it.
- `remove_remainder` (default false): the body left after this step is
  removed, all its pieces (the block inside a cabinet, on the last step).
- `sheet_parts` (default false) and `rules`: each panel a sheet part, see
  [Panelize's Sheet Parts](#panelizes-sheet-parts).
- The slabs of one step must not overlap: faces that meet at an edge go in
  separate steps. Otherwise the feature fails: `the panels of two faces
  overlap: faces that meet at an edge are panelized in separate steps, the
  first one running through the corner`, both faces in its places, its
  detail naming them (`Kernel::overlap_volumes` of the slabs, 1e-6 mm³).
- `result`: `bodies` (default) or `components`. With `components` the
  document adds a `component_from_bodies` feature right after the
  Panelize for each panel, in the same undo step: each panel moves into a
  component of its own, placed where it is. An edit keeps those in step
  (new faces get one, faces gone and a change to `bodies` remove them; a
  component that has features, occurrences or drawings of its own
  refuses that: `Left has features, occurrences or drawings of its own;
  delete them first, or keep Result Components`). They use the panels, so
  the Panelize is deleted with its dependents.
- Names: after the recompute, a panel without a name is named by its
  face's outward normal in the component's axes, `Left` (−X), `Right`
  (+X), `Front` (−Y), `Back` (+Y), `Bottom` (−Z), `Top` (+Z), else `Panel
  <n>` (the face's place in `faces`), unique among the bodies of its
  component (`Left (2)`); the component made for it takes the same name.
- Materials: when the Panelize is added or edited, each panel without
  looks of its own takes the body's material and appearance (those of the
  body it was split from when it is a piece without its own; with
  `components` also the default material of the body's component, which
  its own component would not give it).

A cabinet of a box is three steps: the sides, the back, then the top and
bottom with `remove_remainder`. A 600 × 400 × 300 box with 18 mm panels
gives sides of 2 160 000 mm³, a back of 3 045 600 mm³ and a top and bottom
of 3 878 064 mm³ each, and no remainder.

Tests: `core/model-tests/features-surface/src/panelize_tests.rs` (the mock
kernel's box booleans: that cabinet, two faces at an edge refused, Result
Components and back to Bodies, a thickness parameter changed; a cabinet
drawn as one body, its uprights bodies with `split_remainder` and their
ids kept across edits, one body without it),
`tools/ui-panelize-test.sh` (the shared `tools/ui-scripts/panelize.mitcad-ui`
on `tools/ui-scripts/panelize.json`: the cabinet's three steps on OCCT,
each panel's volume; the cabinet of `panelize-loose.json`, a browser row
for each upright).

### Panelize's Sheet Parts

A [Panelize](#panelize) with `sheet_parts: true` makes each panel a sheet
part of one panel, so that it is listed with its dimensions in the
`sheet_metal_list` query (the Bill of Materials' Sheet Parts tab), goes
onto cut sheets with `add_cut_sheet`'s `flat` and is nested like any other
sheet part. Left out it is false: the Panelize makes plain bodies. The
Panelize panel of the app has it on for a new Panelize.

```json
{"type": "panelize", "body": "F1.b0", "faces": ["F1:side3", "F1:side1"], "thickness": "t",
 "sheet_parts": true}
```

- **Its sheet rules.** When the Panelize is added or edited with
  `sheet_parts`, the document adds a `sheet_rules` feature right before
  it, in its component and the same undo step (defaults of new rules:
  bend radius 1 mm, K-factor 0.44, round reliefs 1 × 2 mm), and writes its
  uid into the Panelize's `rules`. The rules' `thickness` is the
  Panelize's own thickness parameter, so a change of either is a change of
  both (an edit of the Panelize puts it back when the rules were given
  another). Their `process` is left out, so the material decides it
  (wood and plastics a laser-cut sheet, metal metal; "Sheet process
  profiles"): the panels' own material (which they take from the body)
  first, then the rules' component's (`Document::sheet_process_of_rules`). An edit that leaves `rules` out keeps the rules it had; an
  edit to `sheet_parts` false removes them, unless another feature uses
  them. Code: `core/model/src/document/panelize.rs`
  (`sync_panel_rules`). Deleting the Panelize (`delete_feature`) deletes
  its rules too, unless a feature that stays uses them, in the same undo
  step; the reply's `deleted` lists them (`DocState::panel_rules_going`). The Sheet Rules panel opened on them
  shows Process **From Material** (rules without a `process`), and OK
  without a change sends them back without one.
- **Rules that give nothing**. When its rules fail, the
  Panelize fails with `the sheet rules of its sheet parts failed:
  <the rules' reason>`; suppressed rules give `the sheet rules of its sheet
  parts are suppressed: unsuppress them, or turn Sheet Parts off`. The
  rules' id is only in the error's detail (the raw error and MCP). Code:
  `features::panelize::rules_unavailable`.
- **Each panel's sheet.** The panel is rebuilt as a one-panel sheet of
  those rules from its face, as Convert to Sheet Metal does without bends:
  the face's outline read exactly from the body the step cut it from, the
  material behind it; the result is the panel's shape and its sheet state
  (`sheet_state`: one chart, no bends), its chart the Panelize's panel
  `<feature>` slot `<i>` (the i-th face). The flat pattern's x axis runs
  along the outline's longest straight edge, so its box (the list's
  `width` × `height`) is the panel's length and width along its own edges,
  not the design's axes. Names (Left, Right, …) come from the chart's
  outward normal. Code: `core/model/src/features/panelize.rs`,
  `core/model/src/sheet/folded/convert.rs` (`panel_plate`).
- **A panel that is no plate** (its volume over the face's area is not the
  thickness, or the sheet of the face differs from it in volume or centre
  of mass: a slanted wall, a thickness that varies) stays a plain body and
  is not listed; the Panelize succeeds with a warning on that face: `a
  panel stays a plain body, not a sheet part: it is not a flat plate of
  the panel thickness behind its face (a slanted wall or a varying
  thickness)`, its detail naming the panel and the face.
- **Result Components.** Each panel's `component_from_bodies` carries its
  sheet state into its component, which owns it then; the list names that
  component.
- **Leaving the list.** A later feature after which a Panelize's sheet
  part is not a valid sheet (a dado or a pocket that does not go
  through, a scale; the sheet adapter's own reason) gets a warning: `a
  panel made as a sheet part is no longer one and has left the sheet list:
  <reason>`; its detail names the body. A cut through the panel keeps it a
  sheet part, and a move keeps it, without a warning. Code:
  `core/model/src/recompute.rs` (`Walk::apply`), the text
  `features::panelize::left_sheet_list`.

The cabinet of [Panelize](#panelize) with `sheet_parts` lists five 18 mm
rows: Left and Right 400 × 300, Back 564 × 300, Top and Bottom 564 × 382,
each with 0 bends.

Tests: `core/model-tests/features-surface/src/panelize_sheet_tests.rs`
(mock kernel, `MockKernel::box_face_outlines`: the cabinet's rows, kinds
and rules, the thickness parameter changed, the process from a wood,
Result Components, a nested cut sheet, a Panelize without the option, the
option turned off and on by edits and undone, a panel that is no plate, a
scale that takes a panel out of the list and a move that does not; and,
a delete with its undo, rules another Panelize uses, OK on
the unchanged rules, rules that fail or are suppressed) and the
UI test `tools/ui-scripts/panelize.mitcad-ui` (app/COMMANDS.md,
"Panelize's Sheet Parts").

## Cell Grid

```json
{"type": "cell_grid", "profiles": [{"sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "size": "8 mm", "web": "2 mm", "depth": "4 mm"}
{"type": "cell_grid", "profiles": [{"sketch": "F2", "region": "r{c5}"}], "shape": "polygon", "sides": 8,
 "rows": "square", "size": 6, "web": 1.5, "through_all": true, "direction": "symmetric",
 "angle": "15 deg", "anchor": {"sketch": "F2", "point": "p9"}, "clip": "snap", "margin": 1,
 "targets": ["F1.b0"]}
{"type": "cell_grid", "profiles": [{"sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "keepouts": [{"sketch": "F5", "region": "r{c1}"}], "keepout_clip": "free",
 "size": 6, "web": 2, "depth": 4}
```

Vents, grilles and lightening patterns in one feature: the
closed profiles of a sketch filled with cells of one shape, a size and a
web between them, kept out of the keep-outs, and cut out of the bodies in
one operation. The application's command is Cell Grid in SOLID › Create,
after Hole ([app/COMMANDS.md](../../../../app/COMMANDS-3.md#cell-grid)).

- **The field**: `profiles`, regions of one sketch (a planar one: a sketch
  on a curved face is refused as in Revolve). Their distinct loops nest: a
  point is in the field when an odd number of them encloses it, so an
  outer loop is a field, a loop inside it a keep-out (a region's hole, a
  boss, a screw hole, a label) and a loop inside that a field again. A
  region and the region filling its hole picked together are the same
  field as the first alone (the hole's loop and the filling region's
  outline are one loop). Lines are exact; arcs, circles, ellipses and
  splines are followed within 0.0001 mm, every clearance measured with
  the curve's bulge past its chord, so that a cell never comes closer
  than asked.
- **The cells**: `shape` `hexagon` (the default), `square`, `triangle`,
  `circle` or `polygon` (`sides`, a whole number from 3 to 64, default
  8), each of inscribed diameter `size` (at least 0.001 mm), `web` (at
  least 0.001 mm) between neighbours. The lattice, `p = size + web`: cell
  `(i, j)` at `(i p sqrt(3) / 2, i p / 2 + j p)` for hexagons (a flat top
  at angle 0) and for circles and polygons in `rows: staggered` (the
  default), at `(i p, j p)` for squares and for `rows: square`; triangles
  of `t = size / 2 + web / 2` at `(i sqrt(3) t, 3 j t)`, pointing down and
  `t` higher where `i + j` is odd. A polygon (a flat side at the bottom)
  has as its pitch its width across each neighbour's direction plus the
  web, so that neighbours keep the web. The lattice is turned by `angle`
  about the `anchor` and placed with cell `(0, 0)`'s centre on it:
  `anchor` is a point (a sketch point, a vertex, a construction point, a
  fixed point) projected onto the sketch plane, the sketch's origin by
  default. Two fields with the same anchor, angle, shape, size and web
  share one lattice, so a grid split over two parts lines up.
- **Edge cells** (`clip`): `whole` (the default) keeps the cells inside
  the field, each at least `margin` (default 0, not negative) from every
  edge of the field and its keep-outs; `snap` makes a cell an edge
  crosses the largest piece of it cut along the cell's own lines that
  fits as a whole cell does (a hexagon: the 5/6 left by a corner cut
  between every second corner, a half between opposite corners, or a
  corner triangle; a square: a half across its middle or a diagonal
  half; triangles, circles and polygons have none, so their edge cells
  are left out); `free` trims a cell an edge crosses to the field as
  drawn (the cells' tool intersected with the field's prism), leaving out
  a piece smaller than 1% of a cell, and keeps no margin (a margin with
  `free` is refused).
- **Keep-out profiles** (`keepouts`): regions of one sketch
  in the field's plane (the field's sketch or another, its normal either
  way, within 0.0001 mm), each kept clear as drawn whatever the nesting,
  also where it crosses the field's edges: a point is in the field when
  an odd number of the field's loops encloses it and no keep-out region
  holds it (a keep-out region's own hole is not kept clear). All share
  the field's lattice. Refused: keep-outs of two sketches (`the keep-out
  profiles must come from one sketch`), in another plane (`the keep-out
  profiles must lie in the plane of the field's profiles`), a region
  picked in both lists (`a region is picked both as a profile and as a
  keep-out profile`), keep-outs over the whole field (`the keep-out
  profiles cover the whole field`).
- **The keep-outs' edge cells** (`keepout_clip`; none: as
  `clip`): `whole`, `snap` or
  `free` for every keep-out's edges, the loops nested in the field at an
  odd depth and the keep-out profiles; the other edges keep `clip`. A
  cell an edge of a `whole` kind crosses is left out; else one a `snap`
  kind crosses becomes the largest snapped piece that only edges of a
  `free` kind still cross; a cell or piece only `free` edges cross is
  trimmed (at keep-out profiles the trimmed tool is also cut by their
  prism, swept from their own sketch, its faces `<feature>:side(s<sketch>.c<n>[…])`).
  The margin is kept from the edges whose mode is not `free`; it is
  refused only when both modes are `free`.
- **The cut**: `depth` (> 0) or `through_all` (through every target,
  from the cells' box); `direction` `negative` (the default: against the
  sketch normal, into the body a sketch on its face lies on), `positive`
  or `symmetric` (the depth to each side). `targets`: the bodies cut;
  none: every body the cells reach. All cells are swept as one extrusion
  of their outlines, the tool, and the targets are cut once
  (`base::apply_tool`): the bodies keep their ids and the input shapes
  are not changed. A listed target the cells do not reach is a warning
  (`the cells do not reach body F4.b0`).
- **Names**: side `k` of cell `(i, j)` is swept from curve `c<n>`, `n =
  2^30 + k + 128 (2048 I + J)` with `I = (i + 1024) mod 2048` and `J =
  (j + 1024) mod 2048`; the line a snapped piece is cut along is side
  100. A cell's faces are `<feature>:side(c<n>[c<before>,c<after>])`
  (a circle's `<feature>:side(c<n>)`), its floor `<feature>:end(r{…})`;
  a fillet on a cell's edge follows edits that keep the cell (a larger
  plate, a larger field). Cell `(0, 0)`'s side 0 of a hexagon:
  `F3:side(c1342308352[c1342308357,c1342308353])`. A trimmed cell's
  faces along the field's edges are the field's prism's,
  `<feature>:side(c1[c4,c2])`.
- **The count**: at most 1000 cells (a plate of about 700 hexagons is
  one feature); more are refused with the count
  (`the grid has <n> cells, more than the 1000 one Cell Grid cuts: use
  larger cells or a smaller field`; a field that would hold over 4000 by
  its area: `the grid would have about 6928 cells, …`), and a field
  whose box spans over 200000 lattice positions is refused before
  planning. A refused grid fails as a whole: no cell is cut. The preview's
  and the feature's remark (`remarks`, the panel's message) gives the
  count and the open area: `61 cells, open area 3380.96 mm² (56.3% of the
  field)`, `81 cells (61 whole, 20 snapped), …`, `85 cells (61 whole, 24
  trimmed), …`.
- **Refusals in words**: `the web between cells must be greater than
  zero, got 0`, `the cell size must be at least 0.001 mm, got …`, `a
  polygon cell has 3 to 64 sides, a whole number, got 2.5`, `the cells'
  depth must be greater than zero, got -1`, `the margin must not be
  negative, got …`, `no cell of size 70 mm fits in the field: use smaller
  cells, a thinner web or margin, or trimmed edge cells`, `the field's
  loop is not closed: c2[c1,c3] and c3[c2,c4] lie 0.5 mm apart`, `the
  profiles enclose no area to fill with cells`.

Values are parameters: `size`, `web`, `depth`, `angle`, `margin` and
`sides` (unitless). The planning is a pure function in Rust without the
kernel (`core/model-leaves/src/features/cell_grid/plan.rs`, `plan`, unit-tested
on its own in `plan_tests.rs`); the feature is
`core/model/src/features/cell_grid.rs`. The `.solidcraft` import maps the
file's cell grids to it (`core/import-solidcraft/docs/solidcraft.md`).

Tests: `core/model-leaves/src/features/cell_grid/plan_tests.rs` (a 100 x 60
rectangle of hexagons of size 8 and web 2: 61 whole, 81 snapped and 85
trimmed cells; a circle keep-out with a margin; two fields on one
lattice; each shape's area by its formula; the refusals),
`core/model-tests/features-surface/src/cell_grid_tests.rs` (mock kernel:
one sweep and one cut, the faces' names, both ways, symmetric and
through all, snapped and trimmed cells, a fillet on a cell's edge through
edits of the plate and the field, a target not reached, the refusals),
`tools/cli/tests/cell_grid.json` (ctest `cli.cell_grid`, OCCT: the
volumes removed equal the cells' area times the depth within 1e-6
relative, whole, snapped, trimmed, through all, circles, a circle
keep-out, a fillet on a cell's edge through a longer plate; a keep-out
profile of another sketch, a keep-out rectangle across the
plate with whole, trimmed and snapped edge cells of their own); the
keep-out tests in `plan_tests.rs` (a plate of about 700
hexagons with several fields, a nested circle and a keep-out profile; a
keep-out profile equal to a nested loop; the keep-outs' own edge mode;
keep-outs of a turned and mirrored sketch; squares and circles) and in
`cell_grid_tests.rs` (another sketch's keep-out, trimmed at it, saved
and reopened, a fillet kept, the refusals, about 700 cells),
`core/import-solidcraft/src/tests.rs`
(`a_cell_grids_keep_out_edge_cells_come_in`) with
`core/solidcraft/tests/designs/cell-grid.solidcraft.json`, and the UI
test `tools/ui-scripts/cell-grid.mitcad-ui` (`tools/ui-cell-grid-test.sh`).

**Timing the ceiling**: `tools/cell-grid-timing.sh` makes a
plate of about 700 to 1000 cells (`tools/ui-scripts/cell-grid-plate.json`: 320 x
180 x 10, two field rectangles of 145 x 160 10 apart, a circle of
diameter 40 nested in the left one, a keep-out rectangle of 40 x 60 of
its own sketch across both inner edges) and times, for hexagons of web 2,
4 deep, each case's preview, OK and Recompute All:

| Cells | Size | Edge Cells | Keep-Out Edge Cells | Cells by the lattice |
|---|---|---|---|---|
| about 700 | 6 | Whole | Trimmed | 752 |
| about 700 | 6 | Snapped | Trimmed | 716 to 862 |
| about 700 | 6 | Trimmed | Whole | 822 |
| about 1000 | 4.88 | Whole | Trimmed | 993 |
| about 1000 | 5.4 | Snapped | Trimmed | 829 to 985 |
| about 1000 | 5.2 | Trimmed | Whole | 986 |

first in the model (`tools/ui-scripts/cell-grid-plate-timing.json`, run
by `mitcad-cli run --open <plate> --timings --answers <answers.json>`:
`Timing steps[i] preview cell_grid`, `add_feature`/`edit_feature`,
`recompute`; the previews' remarks in the answers), with the guards (size
1.7, about 3660 cells by the area: planned and refused with its count,
the plate left uncut; size 1.4, about 4330: refused before planning; two
squares of 10 whose box spans 198370 lattice positions planned and cut,
203280 refused), then through the panel in the application
(`tools/ui-scripts/cell-grid-plate-timing.mitcad-ui`, `MITCAD_LOG_TIMING=1`:
the `Timing worker` lines and `Recomputed <n> feature(s) in <t> ms`). The
outputs and `summary.txt` go to `build/cell-grid-timing/`, or to the
folder `CELL_GRID_TIMING_OUT` names. The numbers
are a release build's (`UI_APP=build/rel/app/mitcad
tools/cell-grid-timing.sh`): a debug build's model is several times
slower.

## Cuts that keep the solid in the tool

A cut keeps nothing of its tool's inside. A cut whose result has a solid
that lies inside the tool (its box, without tolerances, within the
tool's within 0.01 mm, and a point inside it inside the tool) is wrong,
with or without a join tolerance: the geometry kernel did not find where
the tool's faces lie on the body's within micrometres, split the body
there and took the material inside the tool for a solid of its own. Such
a cut counts as one that lost a section (as one with unused faces or new
internal edges does): it is tried again with fuzzy values, and where none
helps, the exact result stands. A solid so thin that no point can be proved
to lie inside it is not judged. A thin ring that stands round the tool (a
ball of radius 10 bored through with radius 9.999) is not inside it and
stays.

In a design with a join tolerance (`Kernel::cut_within`), the fuzzy value
taken is the smallest that gives a valid result of all its faces and
keeps no wall thinner than the tolerance along the tool: two faces of a
piece that both lie on the tool's faces and on each other within the
tolerance, their outward normals opposite. Where every such value keeps
one, the smallest that gives a valid result stands.

An example, an imported tube end cap: a cut whose sketch projects the
cap's earlier walls (a fillet and a side among them) has its walls on the
cap's within 1.6e-4 mm. The exact cut keeps 302 mm³ of the 622 mm³ it
takes away as a second solid inside the tool; a fuzzy value of 1e-5 mm
leaves two walls 1.6e-4 mm thin; 1e-4 mm gives the file's body. The check
for a face bounding no material runs beside these: it finds walls of no
thickness, not walls 1.6e-4 mm thin. Test: `f3d.corpus_designs` (the
cap's row file in `tools/cli/f3d-designs/`, every item parametric).

## A slot's floor and a low wall

The rounding of such a floor edge is described with the fillet: [A slot's floor rounded past a low wall](dress-ups.md#a-slots-floor-rounded-past-a-low-wall).

## A frame along sketch lines

The members one `build_place` with `lines` makes ([Along sketch
lines](#along-sketch-lines)) are one frame: one component,
one timeline group, one edit for their part and size, one removal.

```json
{"cmd": "build_place", "part": {"source": "S1"}, "lines": {"curves": [{"sketch": "F1"}]}}
{"cmd": "build_edit", "component": "C3", "set": true, "config": "50x50x4"}
{"cmd": "build_edit", "component": "C1", "part": {"source": "S2"}, "config": "60x40x3"}
{"cmd": "build_remove", "component": "C3", "set": true}
```

- **Its name and component.** The frame is named `Frame 1`, `Frame 2`,
  ... (the first name no component, timeline group or other frame has).
  Its members are placed in a component of its own, named after it, in
  the BUILD host: its occurrence there is grounded at the host's origin
  and flexible with free parts ([Making an occurrence
  flexible](assemblies.md#making-an-occurrence-flexible)), so that the
  member's edge frame, bound length and joint stay the host's features:
  the edge frame still names its sketch line through its occurrence path
  from the host, and the host's joint places the member inside the
  frame's component, for that occurrence alone. A member still follows
  its line when the sketch changes, and the Browser shows one row, the
  frame's component, with its members in it.
- **Its timeline group.** The frame's features (each member's edge
  frame, bound length, derived part and joint: four a member) are one
  timeline group named after it, `folded` (the `timeline` query's group
  `"folded": true`, kept in the design file): the timeline shows it
  folded the first time it shows it. When the features cannot be grouped
  (the timeline marker was inside another group), the frame stays
  without a group and `warnings` says so.
- **The answer.** `build_place` adds `frame`: `name`, `lead` (its first
  member, whose record keeps the frame), `component` and `occurrence`
  (its own component and that component's occurrence in the host) and
  `group` (null when not grouped). The undo step stays `Place <part>
  along sketch lines: <n>`.
- **Its records.** Each member's `build_parts` row has `frame` (the
  lead), `member` (`line.1`, `line.2`, ... in the order of the lines),
  `frame_component`, `frame_name` and `frame_kind` (`lines`; a timber
  frame's members `timber`); the lead's `framing` has `name`, `count`
  and `lines` (the `lines` picked) and a null `definition` (a timber
  frame's). The cut list's rows go by frame, as a timber frame's do.
- **One edit.** `build_edit` with `set: true` on any member, or on the
  frame's own component (no `set` needed), gives every member `config`
  (another row), `part` (another part: `{source}` or a library reference
  as `build_place`'s, its row `config`) or `parameters`, in one undo step
  `Edit <frame>`. Each member is edited as one member's `part` or
  `config` edits it, below: it stays along its line with its alignment,
  turn and direction, its bound length and its joint's conditions
  (`start_meets`, `end_meets`, a shared miter's angles); once all of them
  changed, the joints keep their sections anew (a miter's outer corners
  meet at the new size, a T's stem stops at the new near side). A source
  no part uses any more goes in the same step, so no component, parts
  list row or source is left over. The answer: `changed` (`frame`, then
  `part`, `config`, `parameters`, `corners` as given) and `frame` (`name`,
  `lead`, `component`, `members`, `count`, `corners`). Refused in words,
  nothing changed: another field (edited on one member), no `part`,
  `config`, `parameters` or `corners`, a part that is no profile cut to
  length, a row a member's source does not have; `set` on a part in no
  such frame; a timber frame's `frame` on it.
- **Its corners.** `corners` (`mitre`, `butt` or `none`, as
  `build_place`'s `lines.corners`) in that edit, alone or with a swap,
  treats every joint of the frame anew in the same undo step, as a
  placing with those corners treats it: the joints the members keep with
  one another now are left square first (an end joined to a profile outside
  the frame keeps that joint, and `framing.corners` does not count it), then each L mitered or butted (the member of
  the line picked first running through), each T's stem to the near side
  and three or more ends at a point as the placing does, `none` leaving
  every end as drawn; after a swap, at the new size. The treatment is
  recorded with the frame (the lead's `framing.lines.corners`). Without
  `corners` the joints stay as they are, also ones changed one by one
  with `joint`. The lead's `build_parts` row says how the joints are
  treated now in `framing.corners`: `mitre`, `butt` or `none` when every
  joint is as that treatment makes it, `custom` when they are mixed or
  changed one by one. `corners` on one member without `set`, or on a
  part in no such frame, is refused in words (`joint` changes one
  joint). What the treatment cannot make is said in the answer's
  `warnings`, in the placing's words: a miter of members
  that do not meet in a corner, two members stopping at three or more
  ends that would still overlap (their ends left square); the list is
  left out when there is none. Profile Frame shows them in its panel
  while it previews and in the status bar after Change, as Profile
  shows a placing's.
- **Another part for one member.** `build_edit` with `part` on a member
  along a sketch line or an edge, alone, gives it that part: the derived
  part's source, row (`config`, else the one `part` names, else the
  source's default) and option values (the new part's defaults, then
  `parameters`), its length the bound length's under the new part's own
  name for it, its section's alignment and turn worked out anew; its
  automatic name follows the new designation. A part that is no profile
  cut to length is refused; another part is refused for a part not
  placed along a line or an edge. Derived Component's Row still changes
  one member's row.
- **Remove.** `build_remove` with `set: true` on a member, or on the
  frame's own component, takes every
  member and the frame's component; the group goes with its features.
  One member removed alone leaves the others in the frame (the lead's
  record handed to the next member). Undo brings the group, its members
  and the frame's component back; redo takes them again.
- **Designs placed before.** Members placed along sketch lines before
  this have no frame: they stay flat in the host, each edited and
  removed alone; `set` is refused for them.

Tests: `core/model-tests/build-frames` (`line_frame_5579_tests.rs`: the
report's 500 x 300 mm rectangle, one component and one folded group, a
size and a part swapped for every member with the miters and a T kept,
removal with `set` from a member or the frame's component, undo and redo,
refusals; `line_frame_5893_tests.rs`: the preview's ends against the
placed ones for Miter, Butt and Square, a T and three ends at a point,
`corners` alone and with a swap against a new placing, mixed joints kept
until `corners`, refusals; `line_frame_5983_tests.rs`: Delete Frame and
a Corners edit saved and opened again, the preview after reopening
equal to the committed ends, a joint whose corner warns) and
`cli.build_line_frame` (the real
kernel: the rectangle and a stem, their volumes before and after the
swap, the old source gone, undo, removal).

## A sketch's region as a profile's section

A profile's section can be a closed region of a sketch of the design
instead of a library's component (an angle of unequal legs drawn in a
sketch, say): `part` is `{"section": {"sketch",
"region"}}`, the region as a profile reference names it (`sketch`, the
region's key `r{…}`). No library is needed. Profile's Custom Sketch
Profile sends it (`app/COMMANDS.md`, "Profile: Custom Sketch Profile").

```json
{"cmd": "build_place", "part": {"section": {"sketch": "F1", "region": "r{c3,c4,c5,c6,c7,c8}"}},
 "at": {"point": [0, 0, 0]}, "length": "1000 mm"}
{"cmd": "build_place", "part": {"section": {"sketch": "F1", "region": "r{c3,c4,c5,c6,c7,c8}"}},
 "lines": {"curves": [{"sketch": "F9", "curve": "c3"}, {"sketch": "F9", "curve": "c4"}]}}
{"cmd": "build_edit", "component": "C3", "part": {"section": {"sketch": "F1", "region": "r{c3,c4}"}}}
```

- **The section.** One closed region of a sketch on a plane, with its
  holes (a hollow section stays hollow), as it is now: a key the sketch
  does not have (an open outline has no region), a region bounded by a
  face's edges, a sketch on a curved face and a 3D sketch are refused in
  words; `section` beside `library`, `component`, `source`, `config` or
  `parameters` is refused. Its bounding box is centred on the member's
  axis and the sketch's own x and y axes are the member's X and Y: zero
  rotation is the sketch's. `rotate`, `flip`, the offsets, Along sketch
  lines' `align` and every other placement field work from there as for
  a library's profile.
- **Its source.** The first placement adds a source of the design for
  the region (`library_sources`, kept in the design file with
  `section`), named after the sketch (`Sketch1 profile`, then `Sketch1
  profile (2)` for another region); each later one of the same region
  uses it again, so the members of one region share it and two regions
  never do, even at equal lengths. Its design is made by MitCad: the
  sketch's curves and points where the sketch solved them, fixed, the
  region extruded along +Z by its length parameter `L` (1000 mm by
  default), the frames `end_a` and `end_b` of a library profile. Its
  `build` says `role: profile`, the length parameter and the section's
  box (`section.width`, `section.height`); no system, no slots, no
  supplier, no material, so the cut list gives no mass. Its designation
  is `<name> L=<length>`. It is not a library's part: `library_parts`
  leaves it out, `update_library_parts` refuses it, and `build_parts`
  names it in each member's row (`section`: `{sketch, region}`, null
  for a library's part).
- **It follows the sketch.** An edit that changes the sketch makes the
  section's design again from it and recomputes, in that edit's undo
  step: every member of the section takes the new outline, keeping its
  length, placement and ends. The joints along sketch lines that keep a
  member's section (*Joint conditions*) keep the new one in the same
  step, each with its condition: a miter's outer corners meet at the new
  size, a T's stem stops at the new near side and a butt runs to the new
  outer corner. A member reads the sketch when it is evaluated: when the
  sketch or the region is gone, or a change split the region, the member
  fails, saying so (pick the section again; the
  member keeps no other shape); a change that renamed the region (as
  Extrude finds a region again) is a warning on the member.
- **Everything else as for a profile.** Preview (`build_preview`) and
  `build_place` use the same section and placement; Along sketch lines
  puts it on each line; `build_edit` changes its Length, Placement and
  Ends, and `part` with `section` gives a member along a line or an edge,
  or every member of a frame along sketch lines (`set`), that section
  (a sketch drawn after the member moves to just before it in the
  timeline, before the member's timeline group, with the later sketches
  and construction geometry it lies on, in the same undo step; refused,
  in words, when it needs anything else made after the member or follows
  a later change of a body);
  the cut list groups members by section, length and ends. A copy of a
  member brought from another design (Insert Component as a copy) keeps
  the shape its section had there, no longer following a sketch. Discard
  History and its Flatten keep the sketch, as they keep the members.

Tests: `core/model-tests/build-frames` (`sketch_section_5762_tests.rs`:
the reported unequal-leg angle at 1000 mm without a library, preview and
place alike; a hollow section's hole; the angle along two sketch lines,
a line moved, the section edited, Length edited, the cut list; two
sections of one length apart; undo, redo, save and reopen; an open
outline refused; a deleted region failing its members; Flatten keeping
the section's sketch, which the members go on following;
`section_joints_6248_tests.rs`: a frame's corners following its section's
sketch as a new frame of that section has them, for Miter, Butt and
Square, a T and three ends; turned, reversed and beside its lines; a
corner changed on its own; the timeline rolled back; another section, a
library's component and back; a section drawn after the frame), `cli.build_sketch_section` and
`cli.build_section_joints` (the real kernel).

### Connector fasteners kept clear

The two screws of a small angle bracket stand square to each other in one
corner, and their heads can meet there. A slot connector's fasteners are
held **0.2 mm** apart; touching is a clash.

Which commands check, and what:

- the fasteners placed: `build_connect`, and `build_preview` of it;
- a connector's fasteners placed anew: `build_edit` with its `flip`,
  `slot` or `fasteners` true;
- all fasteners of the connector when one of them gets another size:
  `build_edit` of the fastener with `config` or `parameters`, and
  `build_swap_fasteners`;
- the fasteners put into holes on opening: `build_upgrade`'s last step.

Each moves them as below and answers `clashes` for those no move clears.
A new size works the places of all the connector's fasteners out anew from
their holes' centres, so they stand as if placed in that size (back in the
middle when a smaller head needs no move), in the command's own undo step.
When a later step of `build_edit` or `build_swap_fasteners` fails or is
cancelled (these moves, or the joints of a member along a sketch line kept
anew), the design, Undo and Redo are as before the command.

- **What is compared.** A screw's head and a washer as cylinders, a nut in
  its slot as a box, each from its part's box and the frame it is held by;
  the fasteners in one hole go together. They are compared with those in
  the connector's other holes, with the fasteners other connectors and
  mounted components brought, with those of the other connectors of
  `slot` `each`, and a head or a washer with the connector's own body
  (rays from its axis, where the kernel casts them). The distances need no
  interference check of the kernel's.
- **The move.** A fastener in an elongated hole (a hole frame with a
  `length`) that runs along its slot moves along the hole, with
  everything in that hole: the least move that clears, both of two moving
  as far when both can, rounded up to 0.01 mm. It stays within the hole's
  length less the screw's shank (measured on the screw; the hole's own
  `diameter` where the kernel cannot), half of it each way, and over the
  slot. Fasteners already placed by another connector do not move.
- **Where it is kept.** In the joints of the hole's nut, screw and
  washer: a `shift` along x in the `frame_override` of side `b`, the
  connector's hole frame. A recompute, a save and a reopen and
  `build_upgrade` leave it as it is; `flip` and `slot` work it out anew.
- **Where no move clears** (round holes, too little play), the fasteners
  of that clash stay on their holes' centres and the answer says so: a
  warning in words in `warnings` and `notices`, whose `places` are the
  fasteners' occurrences (in `build_preview`, which has no parts yet, the
  heads' boxes), and `clashes`, a list of
  `{"with", "fasteners", "frames", "overlap"}`: `with` is `heads` (two screw
  heads), `fasteners` (other hardware of the connector), `connector` (its
  body) or `others` (another part's fasteners); `fasteners` the components
  placed, `frames` the connector's frames its own ones are on, `overlap`
  how far they reach into each other in mm (0 when they only touch or
  have less than 0.2 mm between them). Without a clash the answer has no
  `clashes`.

A connector placed before this keeps its fasteners where they are until
its Flip or Slot, or the size of one of them, is edited. A fastener whose
joint was given another `frame_override` than such a `shift` stays where
that puts it, with the others in its hole.

The `build_clashes` query tells which fasteners touch as they stand, for
example after several commands. `components` (optional) names connectors or
fasteners of theirs, left out every connector of the design. It answers
`clashes`, `warnings` and `notices` as above, all three empty without a
clash; a pair of two connectors is listed once.

```json
{"query": "build_clashes", "components": ["C5"]}
```

```json
{"clashes": [{"with": "heads", "fasteners": ["C7", "C9"], "frames": ["mount_a_hole_1", "mount_b_hole_1"], "overlap": 1.5}],
 "warnings": ["The screw heads of the connector touch each other: use screws with smaller heads"]}
```

Code: `core/model-build/src/clearance.rs` (`room`, `clear`, `play_of`,
`shank_width`, `clear_placed`, `ClearanceBuild::fastener_clashes`),
`core/model-build/src/connect.rs` (`fastener_pieces`),
`core/model-api/src/build.rs` (`add_clashes`). Tests:
`core/model-tests/build-frames/src/connector_clearance_tests.rs`.

### A connector's fasteners off and on

`build_edit` of a placed connector with `fasteners`, on its own (other
fields refuse), one undo step `Edit <name>`; `changed` names `fasteners`:

- `true`: the fasteners its library lists are put into it, planned as
  `build_connect` plans them at its junction with the Flip and Slot of its
  record; those it has now are replaced. The connector stays as it is and
  where it is: its component, name, source, joint and holes (holes it needs
  are cut when it has none). `warnings` and `clashes` as `build_connect`
  gives them. When no fastener can be read, or the connector lists none, it
  refuses and nothing changes; a post base, which stands at no junction,
  refuses too.
- `false`: its fasteners are removed; none: nothing changes, `changed` is
  empty.

A part that is no connector refuses ("the component is no connector: it
brings no fasteners").

```json
{"cmd": "build_edit", "component": "C12", "fasteners": true}
```

Code: `core/model-build/src/connect.rs` (`refasten`, `plan_refit`,
`make_fasteners`). Tests: `connector_clearance_tests.rs` (a slot
connector's, flipped, alone of its source) and `timber_tests.rs` (a
hanger's screws).

## Text options of a placed part

A library part can have text options (Size `HEB 200`, Material
`Steel S355J2`; [parameters.md](parameters.md)). `build_place` takes them
in `part.parameters`, `build_edit` in `parameters`; everything that
depends on them follows, as in a component inserted with options
([Options of inserted
components](parameters.md#options-of-inserted-components)).

```json
{"cmd": "build_place", "part": {"library": "beams", "url": "https://example.org/beams.git", "rev": "v1.0.0",
  "component": "heb", "parameters": {"Size": "'HEB 200'", "Material": "'Steel S355J2'"}},
 "at": {"point": [0, 0, 0]}, "length": 500}
{"cmd": "build_edit", "component": "C2", "parameters": {"Material": "'Steel S235JR'"}}
```

- **Materials and appearances.** When the library's design binds a
  body's material or appearance, or a face's appearance, to its
  parameters (`material_expr`, `appearance_expr`), each body of the part
  has what its source's body has in the part's options. Else the part's
  material is its bodies' in the library's design, or that of the `build`
  block for the row the options choose. They follow every change of the
  row and options, in its undo step: `build_edit`,
  `set_component_parameters`, another version of the source, and an edit
  of the design's parameter that an option is bound to. A material or an
  appearance set on a body by hand, or bound in this design, stays.
- **The row the options choose.** A part whose options have the values of
  one of the table's rows is in that row, whatever `config` it was made
  in: its `build` block's `rows` entry (section, mass per metre,
  material) and its part number are that row's. Options that are no row's
  leave the row of `config`, else the default row.
- **Lists.** The designation writes an option's text for `{Size}`
  (`HEB 200 EN 10365, Steel S355J2, L=500`), in `build_parts`,
  `build_cut_list`, `parts_list` and the part's automatic name. A cut
  list row of such a part has `size` (`Size HEB 200, Material Steel
  S355J2`), and parts of other texts are other rows with stock of their
  own (`Beam (Size HEB 200, Material Steel S355J2)`). A timber member
  that its row names has `size` only with a text of its own. In
  `parts_list` each option's `value` in `options` is its text. The Build
  workspace's lists and their exports show these answers.

Code: `core/model/src/document/build_looks.rs` (the looks),
`core/model/src/build/part_info.rs` (`part_option_values`, `part_row`,
`designation`, `typed_section`), `core/model-build/src/cut_list.rs`.
Tests: `core/model-tests/build-frames`
(`text_options_6280_tests.rs`).

## Living Hinge

```json
{"type": "living_hinge", "profiles": [{"sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "slit_length": "20 mm", "gap": "3 mm", "pitch": "1.5 mm", "slit_width": "0.2 mm",
 "through_all": true, "angle": "90 deg"}
{"type": "living_hinge", "profiles": [{"sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
 "slit_length": 20, "gap": 3, "pitch": 2, "slit_width": 0.8, "depth": 2, "direction": "symmetric",
 "anchor": {"sketch": "F2", "point": "p9"}, "edge_slits": "shorten", "margin": 1, "targets": ["F1.b0"]}
```

Rows of staggered slits cut through a flat plate inside the closed profiles
of a sketch, so that the plate bends there. The slits are in the body, which
stays flat: a part to print, or to cut as it is. A
[kerf bend](sheet-metal.md#kerf-bends-living-hinges) bends a laser sheet's
plate instead and has its slits in the Flat Pattern only, and Kerf Cuts
([manufacturing.md](manufacturing.md)) cuts grooves part of the way into a
board. The application's command is Living Hinge in Solid › Modify, after
Bend Again
([app/command-notes/living-hinge.md](../../../../app/command-notes/living-hinge.md)).

| Field | |
|---|---|
| `profiles` | The area: regions of one planar sketch, read as [Cell Grid](#cell-grid)'s field: a loop inside a profile is kept clear, profiles side by side are one area. |
| `slit_length`, `slit_width` | A slit from tip to tip, and its width, > 0; its ends are round. |
| `gap` | The material between two slits of a row, > 0. |
| `pitch` | Between the centre lines of two rows, more than `slit_width`. |
| `through_all`, `depth` | Through every target, both ways from the sketch, or a depth > 0. |
| `direction` | Which way a depth goes: `negative` (default, into the face a sketch lies on), `positive` (along the sketch's normal) or `symmetric` (the depth to each side). |
| `angle` | The slits' direction from the sketch's x axis; default 0. The plate bends about lines along the slits. (The panel gives the direction of the area's longer side.) |
| `anchor` | A point (as Cell Grid's `anchor`) a slit's middle sits on, projected onto the sketch's plane; none: the slits are centred on the area. |
| `edge_slits` | What happens at the plate's own edge, below: `run_out` (default), `shorten`, `whole`. |
| `margin` | The least material between a slit and the area's edges, the loops kept clear and the plate's edge where no slit runs out, mm, from 0 (default). |
| `targets` | The bodies cut; none: every body the slits reach. A target they do not reach is a warning. |

- **The lattice.** Rows lie `pitch` apart, as many as fit across the area
  with half a slit's width and the margin at either side,
  `floor((V - slit_width - 2 margin) / pitch) + 1` over an area `V` wide,
  centred on it. Along a row the slits' middles lie `slit_length + gap`
  apart, and each row is shifted half of that from its neighbours.
- **The edges.** An edge of the area inside the plate and a loop kept clear
  end a slit half its width and the margin before them. At the plate's own
  edge, of two neighbouring rows the one whose slit's middle is nearer the
  edge runs out through it (`run_out`), and the other keeps
  `min(gap / 2, pitch - slit_width)`, or the margin where that is more, so
  that no strip hangs by one end. `shorten` runs no slit out and `whole`
  keeps the slits that need no change only; both leave a solid border along
  the edge, which keeps the plate from bending: a warning. A piece shorter
  than the gap is left out. No slit runs out through an edge at a flat slant
  to it.
- **The plate's edge** is its outline halfway between its two flat faces
  parallel to the sketch; of a body of several levels, or of several
  bodies, the outline of all of them together.
- **One operation.** The slits are swept as one tool and cut once. The
  bodies keep their ids; the input shapes are not changed. The plate has to
  stay as many pieces as it was: a hinge that would cut one off is refused.
- **Names.** A slit's faces are named by its row and its place along it,
  counted from the area's middle (or the anchor), as `cell_grid`'s cells
  are, so that a longer or wider area keeps the names of the slits it had.
- **What it says.** The remarks (`remarks` of the preview, the `timeline`
  and the `feature` query): `95 slits (rows: 27, whole: 41, shortened: 26, run
  out: 28)` (`1 slit (rows: 1, …)` for one), and where the slits go through a
  plate of one thickness `t`,
  `the slits close at an inside radius of 9.75 mm and an angle of 206.3°`:
  the radius `t pitch / (2 slit_width) - t / 2` at which the two sides of a
  slit meet, and the angle `2 rows slit_width / t` they all close at. That
  is the slits' geometry, not what the material takes.
- **The most slits** in one feature is 1000, as Cell Grid's cells
  (`MAX_SLITS`); more are refused with their number before anything is cut.
- **Sheet metal.** In a sheet metal part the slits are an ordinary cut's
  openings: they are in its Flat Pattern. Slits that a Flat Pattern cannot
  hold (a depth that does not go through) are refused with the reason.
- **Refused in words**: a slit length, width or gap of 0 or less, a pitch
  not over the slit width, a slit not longer than wide, a negative margin,
  an area with no room for one slit, a sketch on a curved face, a body
  without flat faces parallel to the sketch. Slits not longer than the gap
  are a warning: the rows do not overlap and the plate hardly bends.

**On a cut sheet** a slit no wider than the sheet's `kerf` is cut in one
pass: [Kerf compensation on cut
sheets](manufacturing.md#kerf-compensation-on-cut-sheets).

The lattice and the edges are planned in plain Rust
(`core/model-leaves/src/features/living_hinge/plan.rs`, on the planner
adapted in `third_party/solidcraft/living_hinge/`); the feature is
`core/model/src/features/living_hinge.rs`. The `.solidcraft` import maps the
file's `living_hinge` to it
([solidcraft.md](../../../import-solidcraft/docs/solidcraft.md)).

Tests: `core/model-leaves/src/features/living_hinge/plan_tests.rs` (the
lattice of a 100 x 60 area, the three edge modes, an anchor, a slanted edge,
a loop kept clear, no piece that comes loose, names, the limits),
`core/model-tests/features-surface/src/living_hinge_tests.rs` (mock kernel),
`tools/cli/tests/living_hinge.json` (ctest `cli.living_hinge`, OCCT:
volumes worked out by hand in each edge mode, a depth, a sheet metal part's
Flat Pattern, 300 slits), `tools/cli/living-hinge-cut-sheet-test.py` (ctest
`cli.living_hinge_cut_sheet`), `core/import-solidcraft/src/tests.rs`
(`living_hinges_come_in`) and ctest `cli.import_solidcraft` with
`core/solidcraft/tests/designs/living-hinge.solidcraft.json`, and the UI
test `tools/ui-scripts/living-hinge.mitcad-ui`.

## Piping

Pipe lines from library components joined end by end: pipes,
elbows, tees, reducers, flanges and so on. What makes a component a piping
component, the `piping` block of its library and the `port` of its mount
frames, is in [Pipe ends](linked-designs.md#pipe-ends) and
[docs/libraries.md](../../../../docs/libraries.md#piping-components). A
placed one is an ordinary library component with options, joined by one of
its ends; every other command works on it.

```json
{"cmd": "build_piping", "choice": {"material": "Stainless steel", "joint": "press", "shape": "pipe", "size": "22"}, "length": 500}
{"cmd": "build_piping", "choice": {"material": "Stainless steel", "joint": "press", "shape": "elbow_90"},
 "at": {"occurrence": "O1", "frame": "end_b"}, "rotate": "90 deg"}
{"cmd": "build_piping", "choice": {"shape": "pipe"}, "at": {"occurrence": "O2", "frame": "end_b"},
 "to": {"occurrence": "O5", "frame": "end_a"}}
{"cmd": "build_piping", "choice": {"joint": "flanged", "shape": "flange"}, "at": {"occurrence": "O6", "frame": "end_b"},
 "flange_set": true, "weld_seam": true}
```

**Fields of `build_piping`** (each may be left out):

- `choice`: `material`, `joint` (`threaded`, `press`, `welded`, `flanged`,
  `soldered`, `compression`, `push_fit`, `glued`, `grooved`), `shape`
  (`pipe`, `elbow_90`, `elbow_45`, `tee`, `cross`, `reducer`, `coupling`,
  `nipple`, `union`, `cap`, `flange`; a threaded reducer with only outside
  threads is among the nipples too, one with only inside threads among the
  couplings), `other_end` (`inside`, `outside`),
  `size` (at the connected end, as the library writes it), `component`
  (`{"library", "component"}`), `supplier`, `standard`, `options` (the
  component's other options by name, as texts) and `connected_end` (the
  name of the end that is joined). They narrow the components in that
  order; one that is not possible goes to the nearest possible one (a
  `component` does not, see below), and one left out to the given
  component's, the picked end's or the first. At a picked end only what
  goes there is possible, and `joint` is the way the end is joined or one
  that the component goes on with (`press` at a threaded end: a component
  with a thread and a press end). `build_piping` is refused, with the reason,
  when the `shape`, or a `joint` in `by_hand`, does not go to the end.
  `by_hand` lists the
  choices that stay when the picked end asks for others: `material`,
  `joint`, `shape`, `other_end`, `size`, `component`, `connected_end`,
  `options`.
  A component welded to a picked butt-weld end takes that end's wall where
  the libraries have it: a `component` or an option given
  without being in `by_hand` gives way to it, and so does the default.
  At a picked end the options likewise give way to those with which ends
  joined in different ways have one nominal bore (DN), as the ends' `size`
  names it: on a 1 in thread, DN 25, the adapter for the pipe `28 (DN 25)`;
  the nearest one where there is none.
  A `component` that does not fit the picked end is not replaced: nothing
  is placed, and the refusal says why (the thread, the diameter, the size
  or the standard of the flange). In `by_hand` it also goes before the
  choices that are not: they become the component's own, a material, joint,
  shape or size that it does not have included. When the choices given with
  it (those in `by_hand`, or all of them when the component is not) exclude
  it, or no library here has it, another one is placed and `warnings` tells
  it; one in `by_hand` that no library has is refused.
  An option that the rows of a closed table leave open (`open`, such as a
  material) can have each of its listed values.
  A `connected_end` goes with its `component`: when the other choices lead
  to another component than the one given, its first end that fits is
  joined. A reducer's options are offered both ways round, and one of them in
  `by_hand` (`options`) that the `connected_end` given does not have joins it
  by the other end.
- `at`: what it is joined to, as `mount.at` of `insert_component`: a pipe
  end by its `frame`, a point (`point`) anywhere on a placed piping
  component (its free end nearest to the point), a round end or a hole of
  any body, a flat face or a plane. Without it the component goes to the
  origin of the active component.
- `rotate`: the turn about the line. 0 is where the end's x axis lies up
  (along X on an upright line), when the line runs along an axis of the
  component; between two flanges it goes to the nearest whole bolt hole,
  so that the holes meet.
- `depth`: the distance of the two ends, 0 or more, by the way of joining:
  a thread's gap (`gap` of the joint), the insertion depth (press, solder,
  compression, push-fit, glue, socket weld), the root gap (butt weld) or
  the gasket's thickness (flange). Without it the components' own.
- `length`: a pipe's length from end to end, within its `min` and `max`.
- `to` instead of `length`: another free end on the pipe's axis that faces
  it, or a flat face its axis meets. The pipe goes into that end by the
  end's own depth, its length comes from a [bound
  length](#bound_length) and follows when the end or the face moves.
- `allowed_angle`: how much a pipe that runs `to` an end may stand aslant in
  each of its two joints, from 0 to `10 deg`; without it `1 deg`, and 0 where
  an end is welded or flanged. The far end may then lie a little aside: the
  pipe is laid straight between the two ends, neither of which moves, and the
  angle stays in its joints. The pipe's [joint](assemblies.md#joints) has it as
  `aim` (`{"to": <origin>, "limit"}`): its z axis is turned towards that
  origin, about its own, and the pipe's length is the way between the two
  ends (`mode` `to_origin`). When an end moves later, both are worked out
  again, and past the allowed angle the joint keeps the pipe there with a
  warning. An end further aside is refused with how far it is off the axis and
  which way. With 0 the end must be on the axis.
- `flange_set`: a flange with the matching flange of its size and type,
  the gasket between and the bolts with their nuts in all holes, a washer
  under each nut where a library has one. On a picked flange only what is
  missing is added. A flange of several components (a loose flange: a collar
  and the ring that turns on it) gets the same; one with no free flange face
  gets nothing, and `warnings` tells it.
- `weld_seam`: butt welds and socket welds with a [weld](solid-features.md#weld) as
  thick as the wall: a square groove weld through the root gap, a fillet
  weld round a socket's rim, also where the bore has play round the pipe (a
  slip-on flange; the fillet's `root_gap` is the wall). It names the two
  bodies, so it follows them. The two components may be two copies of one.
  The groove has no root gap of its own: it is as wide as the ends are apart
  and follows them, up to 10 mm or three times the wall, whichever is more; a
  wider one gets that `root_gap`, which `build_piping_edit` keeps up. Ends
  without a root gap get no seam, and `warnings` tells it.
- `modeled_threads`: the component's threads cut into its body, as
  `insert_component` has it; without it they are thread data. Nothing for a
  component without threads to model, and for what `flange_set` adds.

What fits: threads as [Gap: joints of threaded
ends](assemblies.md#gap-joints-of-threaded-ends) tells; press, solder, compression, push-fit and glued
ends by the outside diameter, a pipe or a fitting's plain end into a
fitting; butt welds by the outside diameter, with a warning when the walls
differ; flanges by size, pressure class, standard and bolt circle.
Anything else is refused in words and nothing is placed.

The answer: `component`, `occurrence`, `name`, `joint`, `bound_length` (a
pipe with `to`), `set` (a list of `{"role", "component", "occurrence",
"name"}`, the roles `flange`, `gasket`, `washer`, `bolt`, `nut`), `welds`, `next`
(`{"occurrence", "frame"}`, the free end a line goes on from: the one
across from the joined end, a tee's run) and `warnings` (what of a flange
set no library has, a seam that cannot be made, walls that differ, another
component than the one given). One undo step.

**`build_piping_edit`** changes a placed one: `occurrence` with `choice`,
`rotate`, `depth`, `length`, `to`, `allowed_angle` and `modeled_threads` (the
last two left out: as the component has them) as above. What it is joined to stays,
and so do the joints on its other ends, which go to the ends of the same
names, else to those left. A pipe that runs to an end keeps running there
until a `length` is given. Fields left out are the defaults, so give what
`build_piping_part` answers with the change made: a changed shape or
material leads to another component than the one given, but a given one that
does not fit the end it is joined to is refused. The answer: `component`,
`occurrence`, `name`, `misfits` (`{"name", "problem"}` of the joined
components whose ends no longer fit; they stay joined) and `warnings`. One
undo step. Only the one occurrence changes.

The weld seams at its ends stay with the joint: after another size or shape
each joins the new component's body, as thick as the thinner wall is then
(a size typed into the weld by hand stays). A seam that cannot be made, as
with a root gap of 0, stays in the design with its error, `warnings` names
it, and it is there again when a later edit makes room for it.

**`build_piping_remove`** with `occurrence` removes a placed one with what
its timeline cell holds of it (`build_piping_cells`): its joint, its bound
length, its welds and the fasteners in its holes. What is joined to it stays
where it is. The answer: `occurrence` and `name`. One undo step.

**Queries.**

- `build_piping_choices` with the fields of `build_piping`, or with
  `occurrence` and those of `build_piping_edit`: what can be chosen and
  what the choices come to; nothing changes and no library's design is
  read for it but the one placed on an ordinary body. `materials`;
  `joints` and `shapes` (`{"name", "possible"}`); `other_ends` (both, or
  empty when there is nothing to choose); `sizes`; `components`,
  `suppliers`, `standards` (a choice when there are several); `options`
  (`{"name", "values", "value"}`, in the order of the component's table,
  without those whose value follows from the others, such as the insertion
  depth of a reducer's small end); `connected_ends`; `choice` (the choices
  now, its `options` those given that hold) and `moved` (those that were not
  possible, `options` among them); a `component` in `by_hand` that does not
  fit the picked end stays in `choice` and is the first of `components`,
  before those that fit, with `picked` null and the reason in `problem` (one
  that is not in `by_hand` gives way to one that fits, as the panel goes on
  from end to end; one that other choices exclude is in `moved` and no
  longer in `by_hand`); `rotate` (`value`, its
  `step` and `fine` step, and `base`, where 0 is from the target's x axis
  about its z, radians); `depth` (`kind`: `gap`,
  `insertion_depth`, `root_gap`, `gasket`; `default`, `value`); `length`
  (`min`, `max`, `value`, `run`: it has a `to`, `from`: where along the
  target's z it counts from, and laid to an end that may be aside `aside`, mm
  off the axis, and `angles`, in its two joints); `allowed_angle` (`value` and
  `default`, for a pipe on a target); `modeled_threads` (on or off; null for a
  component without threads to model); `picked` (the component: `library`, `url`,
  `rev`, `component`, `name`, `access`, `config`, `shape`, `material`,
  `connected_end`, `options`: the values of all its options, `offered`: the
  version of its library that MitCad Cloud
  offers while the library is not on this computer, which
  `community_library_fetch` gets before it can be placed); `target` (`kind`: `end`, `round`, `flat`; an end as
  `build_piping_ends` gives it); `at` (the target's frame in the design);
  `insert` (the component as `mount_preview` and `insert_component` take
  it: `library`, `parameters`, `mount`; null when its library is not here);
  `problem` (why it cannot be placed, in words) and `notes`
  (`{"level", "message"}`: walls that differ as `warning`, a taper `R`
  thread in a parallel `G` one, which needs sealant, as `info`; only
  the warnings come in the `warnings` of the placing).
- `build_piping_ends`: the pipe ends in the active component and in what
  is placed in it, a mount frame with a pipe thread and no `port` among
  them: `ends`, a list of `occurrence`, `path_name`,
  `component`, `frame`, `feature`, `free`, `size`, `joint`, `side`,
  `wall`, `class`, `standard`, `diameter`, `shape`, `material` and `at`.
  An end is not free when a joint is on it or on another joint origin of the
  same end (on its axis, pointing the same way, from the rim to its insertion
  depth: a socket joined at its stop), when a pipe runs to it, or when it is
  such a pipe's far end. The ends of a component made of several have the
  path to the one they are in.
- `build_piping_part` with `occurrence`: `choice`, `rotate`, `depth` (null:
  the components' own), `length`, `to`, `allowed_angle` (null without a `to`
  end) and `modeled_threads` as
  `build_piping_edit` takes them, `component`, `name`, `shape`, `joint`.

- `build_piping_cells`: `cells`, the placed piping components in the order of
  the timeline, each with the features that the timeline shows as its one
  cell: `occurrence`, `path` (from the root), `component`, `name`, `head` (the
  feature the cell stands at: the joint, or the component's first feature),
  `joint`, `bound_length` (null without), `welds` (with a component placed
  before it), `component_features` (what the library component came with; of
  a component placed several times in its earliest cell only) and `fasteners`
  (`{"component", "name", "occurrences", "features"}` of the bolts, washers
  and nuts in its holes). The matching flange and the gasket have cells of
  their own. Nothing is stored for it.

```json
{"query": "build_piping_choices", "choice": {"shape": "elbow_90"}, "at": {"occurrence": "O1", "frame": "end_b"}}
{"query": "build_piping_ends"}
{"query": "build_piping_part", "occurrence": "O2"}
{"query": "build_piping_cells"}
```

**Lists.** A pipe's `designation` in `parts_list` gives its size, material
and cut length (`Press pipe 22, Stainless steel, 500 mm`): the library's
designation first, then what it does not say already. `build_cut_list` has a row for every pipe of its own size,
material and length, without stock.

**Limits.** The bolts, nuts and washers come from the component libraries on
this computer, by the standard, the thread and the length that a library
gives them, whatever their ids ([which
standards](../../../../docs/libraries.md#bolts-nuts-and-washers)): the
shortest screw that is as long as the grip, the washer and the nut (heights
of ISO 4032, and of ASME B18.2.2 to 3 inches). An inch size without its
threads per inch is the coarse thread, over 1 inch also the one of 8 threads
per inch: the one that the libraries have both a screw and a nut of. What
none has is left out and told, a washer without a word. They are components
of their own: an edit of a flange's size does not change them.
A weld between two copies of one component is left out and told, because
a weld names its two bodies. A pipe already placed can run to an end that
was there before it; for a later one it is placed again.

Code: `core/model/src/pipe_fit.rs` (what fits, depths, angle steps),
`core/model/src/document/pipe_ends.rs` (the design's ends and what a pick
is), `core/model-build/src/piping_choice.rs` (the choices),
`core/model-build/src/piping.rs` (placing and editing),
`core/model-build/src/piping_set.rs` (flange sets, welds),
`core/model/src/fasteners.rs` (what a bolt, a nut and a washer is),
`core/model-api/src/piping.rs`. Tests:
`core/model-tests/build-frames/src/piping_7161_tests.rs` and
`piping_7429_tests.rs`, `piping_7645_tests.rs`,
`core/model-tests/build-timber/src/planning_tests/` (the choices, the angles,
the bolt's length), `cli.piping`, `app.ui-build-piping`.

## Connections

A **connection** joins a profile's end to another profile's
slot with real parts: a connector's body or none, its screws, and every hole
both profiles need. A library lists its connections
([docs/libraries.md](../../../../docs/libraries.md), "Connections"). A
connector component is used as a connection as it is.

A command names one as `connection`:

```json
{"library": "mitcad-parts", "url": "…", "rev": "HEAD", "id": "standard-i5",
 "mounted": false, "flip": false}
```

`url` and `rev` are as a `part`'s. `id` is the connection's, or a connector
component's. `mounted`: ordered mounted in the profile (below). `flip`: a hole
across the profile from its other side. Where two cores lie on one line across
the profile, each hole goes in from the side nearer its core, whatever `flip`
says: from one side, one hole would go through the other.

- **`build_place`** with `connection` makes the connection in the same undo
  step as the profile, where the profile's end meets another's slot. With
  `both_ends` (default true) its other end gets it too, when that meets a
  profile. With `lines` every joint of the frame gets it. The answer adds
  `connections` (the component that leads each: the connector, or the screw
  of one without a connector), `other_end` (whether the other end meets a
  profile) and `notices`. A connection that does not go there is no refusal:
  the profile is placed, and `warnings` say why it was left out.
- **`build_connect`** takes `connection` instead of `part`. `junctions` lists
  more junctions to connect the same way in the one undo step; the answer's
  `members` and `count` are all of them. A junction that is connected already
  is refused unless `replace` is true: what connects it now goes first, with
  the holes only it needs. `disconnect: true` (without `part` or `connection`)
  only takes it away. `replace` and `junctions` work with a connector `part`
  too.
- **`build_edit`** with `set` and `connection` joins every joint of a frame
  along sketch lines that way in place of what connects it now; `null` takes
  the connections away. `changed` has `connection`. A joint that cannot take
  it is named in `warnings`.
- **`build_preview`** of `build_place`'s fields adds `meets`: what a
  connection is chosen by, as a junction of `build_junctions` has it (`kind`,
  `systems`, `a` and `b` with `part`, the library component, and `bores`, the
  core bores' diameters), or null where the profile meets none. With
  `connection` it adds `connection`: `count`, `parts` (`{name, frame}`),
  `holes` (`{component, at, direction, diameter, depth, thread, place}` in the
  design's coordinates), `warnings`, `notices`, `other_end` and `problem` (why
  it is refused, in words, else null). A preview of `build_connect`'s fields
  has the same `connection`. It is made on a copy of the design, so it shows
  what the command makes; the parts' bodies are in `analysis_shape`.
- **`build_junctions`** adds `connection` to each junction: null, or
  `library`, `url`, `rev`, `id`, `name`, `mounted`, `mountable`, `flip`,
  `connector` (true: a connector component) and `components`. `alike` is the
  same text for the junctions of one kind between profiles of the same two
  systems, which *All Similar Junctions* connects together.
- **`library_build_candidates`** with such a `junction` answers `connections`
  and `refused_connections` (with the `reason`, and `needs_mitcad` when only a
  newer MitCad is missing) beside the components, and
  **`library_preview`** gives a connection's picture by its `id` as
  `component`.

```json
{"cmd": "build_place", "part": {"source": "S1"}, "length": "200 mm",
 "at": {"occurrence": "O1", "geometry": {"mount": "F1:mount(slot_x+_1)"}, "offset": 0},
 "connection": {"library": "mitcad-parts", "id": "direct-i5"}, "both_ends": true}
{"cmd": "build_connect", "junction": "C3:end_a|C1:slot_x+_1", "junctions": ["C3:end_b|C2:slot_x-_1"],
 "connection": {"library": "mitcad-parts", "id": "standard-i5"}, "replace": true}
{"cmd": "build_connect", "junction": "C3:end_a|C1:slot_x+_1", "disconnect": true}
```

**What is made.** One connection for each core bore of the end that lies on a
slot of the other profile. The screw is on the bore's axis and the connector's
body is held in the slot. The holes are Hole features of the two profiles and
follow their parts: one into an end or across the profile stands on that end's
mount frame; one through the other profile stands on the screw's axis. The
thread into an end can be a Thread feature instead ("A thread on the core
bore", below). The
leading component's record keeps the connection's definition and the holes. A
hole that two connections share stays until both are gone.

**A thread on the core bore**. A core bore as wide as a tapped
hole of the size is bored (its basic minor diameter: 4.134 mm for M5) leaves
a Hole feature nothing to cut. Where the profile's body has such a bore on
the hole's axis, open at the end and narrower than the thread, the thread is a
cosmetic Thread feature on the bore's own wall, `depth` long from the end; the
bore keeps its diameter. The bore's size must be within 0.35 mm of the hole's
`diameter`: the `diameter` that the profile lists for its bore frame, else the
drawn one. (The drawn bore can be wider than the listed one.) A core that its
grooves leave in pieces, all within 0.05 mm of one centre, has the thread on
every piece, and the `threads` query lists one for each. A narrower bore is
drilled and threaded by a Hole feature. The same holds for a part's own end
machining (`build_edit`'s `machining`) and for the machining of a connector
component. A hole with a counterbore or a countersink stays a Hole feature.
The answers (`holes`, `machining`, the cut list and its codes) give such a
thread as the drilled hole it stands for, with the drill's `diameter`: the
record of the component that brought it keeps that in `threads`
(`{feature, end, point, diameter}`). When the profile gets another part,
length or end cut, the hole or the thread is made anew as the bore then
needs it.

A design saved before with the failed Hole feature keeps it when it is only
recomputed. Its connection chosen again (`build_connect` with `replace`, or
`disconnect` and connect) makes the thread, and so does a `build_edit` of one
of its profiles; an end machining, when `machining` is set again.

**Refused in words** when a profile cannot take it: it has no core bore for
the thread, its core bore is not the size the thread needs, the end is not
square, there is no slot on the side it meets, or the connection is not for
these profiles.

**Warned of**, each a notice with its place: a hex key that cannot get to the
screw since something covers the hole, holes or screws of two connections
that meet inside a profile (also those at two cores of one end), and a screw's head that does not fit in the slot.
A profile changed so that it no longer takes its connection keeps it, with a
warning that says why.

**In the cut list** each hole of a row's `machining` has `place` and `own`
(true: a Hole feature the user made). `place` is `end` (`a` or `b`, the nearer
one), `from_end` (mm from that end to the hole's axis; 0 for a hole into the
end), `side` (`end`, or the side it goes in from: `x+`, `x-`, `y+`, `y-`;
empty for a slanted one), `style` (`simple`, `counterbore`, `countersink`),
`mouth` (the counterbore's or countersink's diameter and depth, or null) and
`through`. A plain hole through is the same from either side when rows are
grouped.

`codes` is `{"a", "b"}`, each null for an end without holes, else `code` (the
supplier's code from the profile's `machining_codes`, or null), `name`,
`mounted` and `own` (the indexes in `machining` of the holes the code does
not cover, which are the user's own work). A code is given only for the holes
it stands for. Whether a hole across the profile is vertical (`D5,5V`) follows
from its direction in the section.

**Mounted.** A connection whose `mountable` is true can be ordered mounted in
the profile. The end's code then stands for the hole and the connector, and
the connector and its screws are not in the cut list's `other`; in the Bill of
Materials their BOM structure is `Reference` unless it is set by hand. When
the profile's library has no such code, the connector stays a component to buy
and a warning says so.

**In an order** a profile that is cut to length is in `left_out`, with `codes`
(`{code, name, pieces}`) for the machining of all its pieces.

Code: `core/model-build/src/connection.rs` (planning, making, taking away,
warnings), `bore_thread.rs` (threads on a core bore's wall), `holes.rs` (the
holes of a profile and their places),
`cut_list.rs` (`end_codes`), `core/model-api/src/build_connections.rs` (the
answers and the preview on a copy), `core/vcs/src/library/connections.rs` (the
manifest's entries, what fits). Tests:
`core/model-tests/build-frames/src/connection_7472_tests.rs` (mock kernel),
ctests `cli.build_connections` (OCCT, the library's own profiles, the
timeline after each connection),
`cli.build_saved_connectors` (a design saved before) and
`cli.library_connections`, and the UI test
`tools/ui-scripts/build-connections.mitcad-ui`.

## Another part for placed profiles

`build_edit` with `part` makes placed profiles from another library part in
their places, one (`component`) or several at once (`components`), whatever
way they were placed:

```json
{"cmd": "build_edit", "components": ["C2", "C3"],
 "part": {"library": "example-profiles", "component": "p20x20-b6"}}
{"cmd": "build_edit", "component": "C4", "part": {"source": "S2"}, "parameters": {"finish": "\"black\""}}
```

- **Fields.** `part` is as `build_place`'s. `components` stands beside
  `component`, never with it, and takes `part`, `config` and `parameters`
  for all of them (without `part`: another row or other values of the parts
  they are made from). Any other field goes on one `component`; there it is
  edited after the part, in the same step.
- **All or nothing**, in one undo step (`Edit <name>`, or `Edit <n>
  components`). The order of `components` makes no difference. A member of
  a [spacing set](#spacing-sets) brings the whole set along, with a warning.
- **What changes.** Profiles cut to length: the first one (at a point, on a
  plane or a face), on a side, on an end straight or at a corner, by two
  points, in parallel, in a spacing set, along an edge or a sketch line.
- **What stays.** The components, their occurrences, their places in the
  timeline and their joints with their offsets, `from`, `rotate`, `flip`,
  `tilt` and `limits`; end cuts and shared miters, joint conditions,
  machining, end caps, `grade`; the length with the parameter or the
  expression that drives it; the component's own properties and a name you
  gave. An automatic name follows the new designation. The other options
  start from the new part's defaults, then take `parameters`.
- **Another section.** Each profile is seated again as it stood: flush with
  an end stays flush, on the middle stays on the middle, a corner closes at
  its outer corner, a lying profile rests on its plane, a bound length ends
  at the new side, and a panel fills the opening. A member by two points
  whose length its points gave is cut back again to the members it runs
  between, also when only those change; its points go with the face it lies
  on. A length typed for it, or given in the command, stays. When the new
  part is not cut to the points' distance, or nothing is left between the
  members, the change is refused as placing it would be. A free one moved
  off its points since stays where it is, with its length.
- **What named the old profile's geometry follows** (joints, bound lengths,
  connectors, panels, mounted components, sketches, holes, cuts, ...): a
  mount frame by its name, as Replace Component pairs them ([How mount
  frames are paired](linked-designs.md#how-mount-frames-are-paired)), else
  by its side; a face by what it is in the section (its side, its slot and
  which of the slot's faces, a corner, an end), else by its place.

The answer:

| Field | |
|---|---|
| `changed` | `part`, `config`, `parameters`, and what the other fields changed |
| `components` | each component: `component`, `name`, `changed`, `warnings` (a length outside the new part's limits, an option its rules moved) |
| `unmatched` | what has no counterpart: `feature`, `name`, `field` (which of its references; `length` for a bound length that no longer ends on anything) and `reason`, in words. The feature stays and fails until it is given other geometry; it is never moved to another face unasked |
| `warnings` | about what is on the profiles: a connector, a fastener or a cap whose `build` block does not list the new part's system stays where it is and is named here |

Refused in words, with nothing changed: a member of a timber frame (its
parts are its `frame`'s), a part of another role or not cut to length, on
either side of the change, `component` and `components` together, neither
of them, and another field with `components`.

[`replace_component`](linked-designs.md#replace-component) of a placed
profile by a library's profile cut to length is this change. Connectors are
removed and connected again; screws and nuts are swapped with
`build_swap_fasteners`.

Code: `core/model-build/src/part_swap.rs` (the order of the steps is in its
module documentation), `core/model/src/document/replace_component/swapped_part.rs`
(what follows). Tests: `core/model-tests/build-frames/src/part_swap_7465_tests.rs`
(mock kernel), ctest `cli.build_part_swap` (OCCT: volumes and the ends'
places), and the UI test `build-replace-profile`.

## The source of a Build part

A placed part is made by its derived part, whose `source` says from what;
the record's `source`, and so `build_parts`, the cut list and the parts
list, is always that one. `edit_feature` that gives the derived part another
`source` changes the record in the same undo step, and answers a warning:
the lists are right, but the joints, the lengths and what is placed on the
part stay as they were for the old section, which `build_edit` with `part`
carries over. A source the design does not have is refused. A design saved
with the two apart lists right when it is opened.

`build_cut_list` loses no profile and no panel without a word: one that it
cannot list (its derived part or its source is gone, or the source is not
cut to length) is in `left_out` with its `component` and the `reason`.

## What a placing answers of the part

The answers of `build_place`, `build_connect` and `build_panel` have `part`,
the uid of the derived part, and `mounts`, the names of its mount frames, so
that the next command can name them. In one command array a reference inside
a text does it ([core.md](core.md), *References within a command
array*):

```json
[{"cmd": "build_place", "as": "a", "part": {"source": "S1"}, "at": {"point": [0, 0, 0]}, "length": 600},
 {"cmd": "build_place", "part": {"source": "S1"}, "length": 300,
  "at": {"occurrence": {"ref": "a.occurrence"}, "direction": [1, 0, 0],
         "geometry": {"mount": {"ref": "<a.part>:mount(end_b)"}}}}]
```

A placing that is cut to length, and its `build_preview`, also have `axis`
(`{start, direction}`: the end that was placed and the way into the part)
in the Build host's coordinates, as `at.point` is. A part **lying** on a
plane or a face rests on it: `at.point` is on the plane, and the part's axis
above it by half its section. Then `lifted` (`{distance, direction}`, mm)
and `note`, in words, say so. To have the axis at a point, give the point
that much lower.

## Joining profiles placed earlier

`build_place` with `lines` and `existing: true` ([Along sketch
lines](#along-sketch-lines); code `core/model-build/src/line_join.rs`)
joins the new members to the ones placed earlier along lines of the same
sketch, in the same occurrence of it, as `corners` says. So a rail placed
first and its uprights placed later meet as if their lines were picked
together, each member with its own section, alignment, turn and direction.

```json
{"cmd": "build_place", "part": {"source": "S1"},
 "lines": {"curves": [{"sketch": "F1", "curve": "c4"}], "corners": "butt", "existing": true}}
```

- **The rules** are those of lines picked together, the earlier member
  counted as the one picked first: at an L, `mitre` cuts both ends with the
  shared miter, and `butt` runs the earlier member on to the outer corner
  and stops the new one at its side; a new end on an earlier member's line
  between its ends (a T) stops at that member's near side, which stays as
  it is; an earlier end on a new member's line stops at the new one's near
  side; new ends that meet at the end of one earlier member stop at its
  side. `none` leaves every end as drawn, the earlier ones as they are.
- **Which are joined.** An earlier member is joined where it alone meets
  the new ones, its end is free (no joint, no offset or cut of its own)
  and the two meet as Ends finds a joint (*Joint conditions*: their axes
  cross within 0.5 mm, the ends touch the other's section or come within 5
  mm of it). Its joints also leave it within the lengths its part is made
  in (`build.length`'s `min` and `max`): an end that would take it past
  them, as a butt that runs a rail of the longest length on to the outer
  corner, is not joined; when both its ends move it that way, neither is.
  Anywhere else the earlier member stays as it is, the new ones
  meet each other as they do without `existing`, and the reason is among
  `notes`. Members of another sketch or another occurrence are never
  joined: along a sketch in another component (`occurrence`), those placed
  along that same occurrence of it are.
- **The members a reason is about.** Each reason is also a warning in
  `notices` ([Notices](core.md#notices)), in `build_preview`'s `lines` and in
  the placing's answer: its `places` are the earlier members it is about,
  each by its path from the root (`{"kind": "occurrence", "path":
  "O1/O2"}`). A reason that several members share is there once, with all of
  them.
- **No second member.** A line that has a member already gets no other one
  from a whole sketch or from `chain` (the chain runs on through it);
  `left_out` counts them, and it is refused in words when no line is left.
  A line picked itself still gets a member; the earlier one along it is not
  joined.
- **The answer** adds `existing`, the earlier members joined, and the notes
  to `warnings` and `notices`. One undo step takes back the new members and
  the earlier ones' ends. The new members are a frame of their own; the
  earlier ones stay in theirs, and `existing` is not kept with the frame: the
  joints are
  kept with the ends, as every joint is (*Joint conditions*), so they
  follow the sketch and change with `build_edit`'s `joint`; the ends left
  by a removed member become square.
- **`build_preview`** makes the same plan. Its `lines` adds `existing`, each
  earlier member joined: `component`, `occurrence` (its path from the root),
  `name`, `was` and `length` (now and once joined, mm), `changed` (whether
  its length or cuts change; a member a T ends on does not), `frame` (its
  end A once joined) and `ends` (`{"a", "b"}`, as the new members');
  `notes` and `notices`; and `left_out`. In `joints`, `members` and `through`
  count the new members first, then `existing`. Its shape has the changed ones
  after the new members, as they will be. `count`, `frames`, `lengths` and `ends`
  stay the new members' alone.

Tests: `core/model-tests/build-frames` (`line_join_7751_tests.rs`) and
`cli.build_line_join_reported` (the real kernel, the reported design).
Lines of a sketch in another component: `lines_tests.rs` there.

## Deleting Build operations

What a Build tool made in one go is one **operation**: it can be named,
found at a place, and taken away again with the parts it worked on left as
they were before it. `build_operations` lists them, `delete_set_plan` tells
what deleting a set of components, bodies, features and operations takes
before anything changes, and `delete_set` deletes the set in one undo step.

```json
{"query": "build_operations"}
→ {"count": 1, "operations": [
    {"id": "connection:C2:a|C1:slot_x+_1", "kind": "connection", "name": "Standard",
     "parts": [{"component": "C3", "name": "Plate", "occurrences": ["O3"]}],
     "features": [{"uid": "F21", "name": "Hole1", "component": "C2", "occurrences": ["O2"]}],
     "on": [{"component": "C2", "name": "Bar", "occurrences": ["O2"]},
            {"component": "C1", "name": "Post", "occurrences": ["O1"]}]}]}
```

- `id`: for the commands; the same while what the operation is made of stays.
- `kind`:

| `kind` | What it is | What deleting it leaves |
|---|---|---|
| `connection` | the connector, screws, nuts, holes and end machining of a junction, also without a connector part | the profiles; a hole that another connection needs |
| `fasteners` | the screws and nuts put on a connector | the connector |
| `mount` | a mount's joint, points, holes and hardware; `mounts:…` is every mount of one Mount Component, and each of them has `within` | the component, where it is |
| `wood_joint` | a wood joint, a mortise and tenon or a dogbone feature; the housing, notch or half lap of a junction; a panel's edge in a dado, rabbet or groove | the parts, a panel as large as before |
| `weld` | a weld feature | the parts |
| `end_cap` | an end cap or the cover of a connector | the member |
| `frame_plate` | a base, end or splice plate or a gusset, with the second one of its place, its bolts and its holes | the members, as long as before |
| `ends` | a cut end, or the two ends of a corner (`detail`: `mitre`, `butt`, `near_side`, `far_side`, `cope`, `trim`, `cut`) | the members with square ends |
| `end_holes` | the holes of a part's own ends | the part |
| `spacing_set`, `line_frame`, `timber_frame` | every member with its fasteners and caps | what they were placed on |
| `casework` | the panels, joints and hardware of a cabinet, box or drawer and its parameters that nothing else uses | |
| `gear_drive` | the drive's component with its members | |
| `piping_line` | the piping components joined end by end, with their bolts | |

- `parts`: the components it made, `features` the features with the
  component each is in and the `occurrences` its faces stand in, `on` what it
  worked on, `occurrences` its own occurrences when its components may be
  placed elsewhere too. The faces of a feature stand in every occurrence of
  its component (`""` for the design itself); those of a mount's holes made in
  the assembly (`holes_in` `occurrence`) only in the occurrence they are
  drilled in. The features in `along` below have them too.
- `ends`: the ends it treats (`{"component", "end", "part"}`), whose faces
  `feature_faces` of the derived part `part` names `<part>:end_a` and
  `<part>:end_b`; `cuts`: the cuts of a wood joint that has no feature of its
  own (`{"component", "cut", "part"}`), their faces `<part>:joint_<cut>(…)`.
- `joints`: of each mount that made no hole and brought no hardware, its joint
  (`{"uid", "mounted", "component", "name", "occurrences"}`): `mounted` is the
  mounted component, the others the component the joint is in. Such a mount has
  no faces to show it by, so the application draws its joint's axes.
- With `occurrence` (a path, a uid or a name), `feature`, `point` (in the
  component's coordinates) or `end` (`a`, `b`): the operations there, the
  most particular first (what made the thing, an end's treatment, what a
  picked component belongs to) and a whole of several members last. Empty for
  a plain profile.

```json
{"query": "delete_set_plan", "components": ["O1"], "bodies": ["F4.b0"],
 "features": ["F9"], "operations": ["mount:C7"]}
→ {"delete": [{"operation": "mount:C7", "kind": "operation", "name": "Bracket"}, …],
   "along": [{"component": "C8", "name": "Screw", "occurrences": ["O9"],
              "why": "fastener", "with": 0}],
   "stays": [{"component": "C7", "name": "Bracket", "occurrences": ["O7"], "why": "unmounted"}],
   "keep": [], "components": ["C8"], "features": ["F31", "F32"]}
```

- `components`: occurrences. One goes as `delete_occurrence` takes it, a
  Build part as `build_remove` takes it, a mounted component with its mount,
  the own component of a frame along sketch lines with the frame. One inside
  another of them is left to it.
- `bodies`: each component's go by one Remove Body feature.
- `features`: with those that use them, as `delete_feature` with
  `dependents` takes them: what a joint that goes along placed stays where it
  is, with what is joined to it, and a joint of the list itself lets its parts
  go back. The
  derived part of a Build part stands for the part, those of all members of a
  frame along sketch lines for the frame.
- `operations`: ids of `build_operations`. Also `spacing:<component>` with the
  first mount of a Count set or of a pattern's or a mirror's mounts, whose
  copies name it as their `set` in `build_parts`: the copies go, as
  `build_remove` with `set` takes them (Delete Spacing Set in the context
  menu). `build_operations` lists those mounts as one mount, not as a set.
- `delete`: what goes, in the order it is deleted; `kind` is `component`,
  `member` (a Build part), `body`, `feature` or `operation`, and a frame along
  sketch lines has `profiles`, how many. `with` is the
  place in this list of another that takes it along: it is not deleted a
  second time.
- `along`: what goes with them, each once: a component (`why`: `fastener`,
  `cap`, `part`) or a feature (`hole`, `joint`, `dependent`) with the
  component it is in, and `with`, the one in `delete` that takes it. What is inside a component that goes, and
  the features that place it, are not listed.
- `stays`: the parts that stay and change: `freed` (no longer placed on
  `of`), `length` (its length no longer follows `of`), `squared` (its end
  `end` is square), `unmounted`, `hole` (another connection needs `feature`).
- `keep`: what of the set cannot be deleted here, with `reason` and its
  fields as in [`delete_plan`](core.md#what-deleting-several-features-takes),
  or `reason` `pattern`: the copy of a pattern of components, which
  `blocked_by` makes.
- `components`, `features`: everything gone after it, and `cam`, the nests,
  setups and operations that use one of the features.
- `notices`: the parts that stay where they are and the ends left square, as
  information, and the joints that could not be left square, in words.

`delete_set` takes the same fields and answers with the same. It refuses a
set in which something stays (`keep`), and then nothing is deleted: leave
those out. The application's Delete tool, its Delete key and the Delete
commands of its context menus send what the plan lets go.

Code: `core/model-build/src/operations.rs`, `core/model-build/src/deletion.rs`,
`core/model-api/src/delete_set.rs`. Tests: `delete_set_7845_tests`
(`core/model-tests/build-frames`), `delete_plan_7409_tests`
(`core/model-tests/links`), and in the application
`tools/ui-build-delete-test.sh`.

## Frame plates

Base plates, end plates, splice plates and gussets of a steel frame (the
app's Frame Plate). `build_frame_plate` puts them on profiles and tubes
cut to length. Each plate is a BUILD part of its own: a component named
`<member> Base Plate`, `… End Plate`, `… Splice Plate` or `… Gusset`
(role `frame_plate`, no library source) whose body is a `frame_plate`
feature, joined to its member's end frame by a rigid joint, flipped. It
is worked out from its members at every recompute, so it follows when
they move, turn, get longer or change size. It has its member's material
and look.

```json
{"cmd": "build_frame_plate", "kind": "base",
 "at": [{"component": "C2", "end": "a"}, {"component": "C3", "end": "a"}],
 "thickness": 10, "overhang": [40], "holes": 4, "bolt": "M12", "edge_distance": 20}
{"cmd": "build_frame_plate", "kind": "end", "at": [{"component": "C4", "end": "b"}],
 "thickness": "8 mm", "overhang": [0, 0, 40, 40], "holes": 4, "bolt": "M10",
 "bolts": {"screw": "iso4017", "washer": true, "nut": true}}
{"cmd": "build_frame_plate", "kind": "gusset",
 "at": [{"component": "C2", "other": "C5", "near": [60, 0, 900]}],
 "thickness": "6 mm", "leg1": 80, "leg2": 60, "corner_cut": 10}
```

- `kind`:
  - `base`: a plate across a member's end.
  - `end`: a plate in the place of the member's last thickness, bolted to
    the member the end stands against. Against that member's side the
    bolts go through its wall too; against its end (two members in line)
    both ends get a plate, the second one *mated*. An end that meets no
    member is refused.
  - `splice`: a flat plate on a side of two members in line, over their
    joint; without holes it is one to weld.
  - `gusset`: a plate in the corner of two members at any angle.
- `at`: the places. `component` is the member, `end` (`a`, `b`) its end,
  left out the one that meets the other member; `other` and `other_end`
  the other member; `near` a point near the corner or the side meant, in
  the design's coordinates. A gusset without `other` goes in the member's
  corner nearest to `near` (else to `end`). A member that runs on both ways
  past a corner has its gusset on the side of `near`. `component` may be a
  frame plate instead: its own place. **A place that has its plate has it
  changed**, not doubled (a base plate becomes an end plate and the other
  way round; the other kinds stay what they are).
- `thickness`: greater than 0.
- `width` and `depth` (base, end: across the member along its x and y; a
  splice plate's width across the members, its depth along them), else
  `overhang`: one value for every side, or four, to −x, +x, −y and +y of
  the member, so an end plate can be taller to one side. A splice plate
  without them is as wide as the member and twice as long.
- `corner` (`sharp`, `chamfer`, `round`) with `corner_size`.
- `holes`: 0, 2, 4, 6 or 8, in even rows along the two sides, their
  middles `edge_distance` from the edges (left out: twice the diameter);
  `hole_diameter`, left out the clearance hole of `bolt` (`M12`) in `fit`
  (`fine`, `normal`, `coarse`); `slot_length` over all and
  `slot_direction` (`x`, `y`) for slots.
- `direction` of a base plate: `outward` (past the end) or `inward` (the
  member shortened by the thickness, the plate in its place).
- `level` of a base plate: `none`, `up` (square to the design's up
  direction) or `plane` with `plane` (a `geom_ref` to a plane or a flat
  face, seen in the occurrence path `plane_at`): the plate is level though
  its member leans, up to 80 degrees, and the member's end is cut to it.
  Its miter, if it has one, goes.
- `side` of a splice plate (`x`, `-x`, `y`, `-y` of the member's end
  frame; left out the side towards `near`, else the one that looks up),
  `both_sides` a plate on the opposite side too: its bolts then go through
  everything between.
- `through`: an end or splice plate's bolts go through the whole member,
  not only its first wall.
- A gusset's `leg1` and `leg2` (left out: as `leg1`) along the members
  from their inner corner, `shape` (`triangle`, `clipped`: its tips cut
  off square to the legs, `nose` high, left out the thickness),
  `corner_cut` (its inner corner cut off, room for the members' weld),
  `position` (`middle`, `side1`, `side2`) with `offset` across the
  members, and `spacing`: two gussets, that far apart middle to middle.
- `bolts` of an end or a splice plate: Mount Component's hardware
  (`screw`, `washer`, `nut`, `length`, `library`, `screw_part`,
  `washer_part`, `size`). Bolts, washers and nuts from the library are put
  in every hole that has something behind it, each bolt long enough for
  what it holds together, its washers, its nut and 2 mm. The length is the
  next one the library has. Left out: no bolts. Changing the plate makes
  its bolts anew, or takes them away.
- `standards_region`: the region whose standards the bolts are named by, as
  [a part's own](#the-standard-a-part-is-named-by); a plate that has bolts
  already keeps theirs.

The answer lists the `plates` (`component`, `occurrence`, `kind`,
`member`, `end`, `other`, `name`, `designation`, `new`), their `count`,
the `bolts` (components) and `warnings`; one undo step, `Base Plate
<member>` (`Base Plate x<n>` for several).

**Warnings, in words.** A hole nearer to an edge than 1.2 times its
diameter; a bolt's head that does not lie flat on the plate; a hole that
meets the member's wall; a hole with nothing behind it; a bolt too short.

**Refusals, in words.** A mitered end without `level`; a plate that would
be inside another component of the frame; members that do not meet, or run
in line (a gusset); a gusset longer than its member from the corner on; a
splice on a round member; an end with an end cap or a cope; holes that do
not fit on the plate or run into each other; a part that is no profile cut
to length. `build_edit` refuses to miter an end that has a plate which is
not level.

**Removing.** A member's record lists its plates among what it `adds`:
they go with it (`build_remove`), with their bolts and the holes they
made, and a plate goes with either of its members. A plate removed alone
gives its member its length back. Both plates of a pair go together; a
gusset of two goes alone.

**The features.**

```json
{"type": "frame_plate", "kind": "base", "member": "F7", "end": "a",
 "thickness": 10, "overhang": [40], "holes": 4, "hole_diameter": 14, "edge_distance": 20}
{"type": "plate_cut", "member": "F9", "plate": "F12", "holes": true}
```

`FramePlate<n>` (`frame_plate`) has the fields above, `member` and `other`
the members' derived parts, `links` where they are seen (by their bodies:
`source` the member's occurrence path, `target` the plate's), `mated` for
the second plate of a pair and `bolt` the bolt's size. Its body `<F>.b0`
lies flat in its component, the thickness from z = 0 up, with an
extrusion's face names; its frames are `<F>:mount(seat)` and, for hole
`i`, `<F>:mount(bolt<i>)` (under the bolt's head, z along the shank) and
`<F>:mount(nut<i>)` (on the far side of what the bolt holds, z towards
it). `PlateCut<n>` (`plate_cut`) is a feature of a member: with `level` its
end cut to the level plate, the cut keeping the end's face name, with
`holes` the plate's bolt holes through it.

**Queries.** `build_frame_plates` lists the design's `plates`:
`component`, `feature`, `lead` (the plate a second one goes with), `kind`,
`member`, `end`, `other`, `other_end`, `designation` (`Plate 120 x 120 x
10`), `size`, `area`, `holes_text`, `thickness_mm`, `fields` (the
command's fields, lengths as their expressions), `given` (its `bolts`,
`fit`, `offset`, `spacing` and `standards_region` as they were given) and
`bolts`. With
`input` (the fields of `build_frame_plate`) it also previews without
changing the design: `preview`, each place with `component`, `name`,
`end`, `other`, `existing`, its `plates` (`outline` and `holes` as points
in the design's coordinates, `along` the vector across the thickness,
`size`, `thickness`, `area`), `warnings`, `hole_problems` (`text` and the
point `at`) and `bolts` (`size`, `length`); and `problems`, each refusal
with the `component` it is about and its `text`.

`build_parts` gives a plate its `frame_plate` (as the query's entries) and
its `designation`, a member its `frame_plates` (`{"a", "b"}`: the base or
end plate there). `build_cut_list` lists the plates in `plates` with the
end caps, equal ones in one row: `designation`, `width`, `height`,
`thickness`, `area`, `holes` (`4 x 14 mm`), `material`, `mass`,
`quantity`, `frame` (true for these, false for an end cap's); a member's bolt holes are in its row's machining, and a member
cut to a level plate has `level` (`{"a", "b"}`, radians) and the length to
saw, its longest side. A plate goes on a cut sheet by its body like any
other plate, with its holes.

Code: `core/model/src/features/frame_plate.rs`,
`core/model/src/features/frame_plate/shape.rs`,
`core/model/src/features/plate_cut.rs`,
`core/model-build/src/frame_plate.rs`; tests
`core/model-tests/build-frames/src/frame_plate_tests.rs`, the command line
test `cli.build_frame_plates` and the UI test
`tools/ui-build-frame-plate-test.sh`.

## Copes

A coped end is cut to the outer surface of the member it meets, so that a
tube sits on another tube. `build_edit`'s `joint` has the condition
`cope`, for an end in a T, in an L (its members need not lie in one
plane), and for one that passes beside the other member's axis:

```json
{"cmd": "build_edit", "component": "C4", "joint": {"end": "b", "condition": "cope", "gap": "1 mm"}}
```

- `gap`: the room left for the weld, the same all round; left out, the
  one the end has, else 0. `with`: the member it is cut to; left out, the
  one it is cut to now, else the nearest the end comes to.
- Round on round, round on square and square on round are cut at any angle
  from 5 degrees up and any offset at which they still touch. An open
  section (a beam, an angle) against an open one is cut to its real
  outline: the flanges are cut so that the web reaches the web.
- The end first reaches past the other member's middle: along sketch
  lines by the joint's condition `far_side`, which keeps it there when the
  lines move, else by the member's own length. Its miter goes.
- **It follows** both members: the cut is made anew where they stand
  whenever they move, turn or change size. The end keeps its frame and its
  face's name (`<F>:end_a`, `<F>:end_b`).
- **Several members coped at one member** near each other: each is cut to
  the ones before it, in the order of the frame's components, where they
  run into each other.
- Another condition takes the cope off, and so does removing the member it
  is cut to.

Refused in words: an end that comes to no member, or not to `with`; a slot
profile or a part that is no profile; an end with an end cap or a plate; a
profile tilted on its side; a member that cannot be made long enough.

The feature is `Cope<n>`, a feature of the coped member after the joints:

```json
{"type": "cope", "member": "F9", "end": "b", "to": ["F5"], "gap": 1}
```

`to` lists the derived parts it is cut to, the first the one it sits on,
`links` where they all are seen.

`build_end_meets` gives each end its `cope`, null when it comes to no
member: `components` (what it is or would be cut to), `coped`, `gap`,
`angle` (between the two, radians) and `problem` (why it cannot be coped,
in words, else null); its joint's `condition` is then `cope`.
`build_parts` gives a member its `copes` (`{"a", "b"}`: `feature`, `to`,
`gap`, `angle`). `build_cut_list` gives a coped member's row `coped`
(`{"a", "b"}`: the angles, radians) and as its `length` the one to saw:
the longest side.

**The template to wrap round the tube.** `cope_template` (`component`,
`end`) unrolls the outside of a coped end flat: `points`, each the way
round the tube and the height along it from the cut's lowest point,
`around` (the length round the tube), `height`, `name`, `to`, `gap` and
`angle`. On a cut sheet it is a part body with `coped`
(`{"body": "F9.b0", "coped": "b"}`). It is drawn 1:1 with the cut as its
upper edge, 20 mm of the tube behind it, a straight line along the tube at
the cut's longest side and the member's name with its end (`Brace (end
B)`); it prints and is written to DXF and SVG as the other parts. It takes
no `face` and no marks. It follows the cope.

Code: `core/model/src/features/cope.rs`, `core/model-build/src/cope.rs`,
`core/model-api/src/cut_sheets.rs`; tests
`core/model-tests/build-frames/src/cope_tests.rs` and `cli.build_cope`.

## Ends trimmed to a face

`build_trim` (the app's Trim/Extend) cuts the ends of several profiles to
one flat face or plane, whatever angle each meets it at. A profile that
passes the face gets shorter, one that ends before it longer, from either
side of it; its other end stays where it is.

```json
{"cmd": "build_trim",
 "to": {"occurrence": "O1", "geometry": {"body": "F2.b0", "face": "F2:side(c7)"}},
 "members": [{"component": "C3"}, {"component": "C4", "end": "a"}],
 "gap": "2 mm"}
```

- `to`: a flat face of a component, a profile's end frame, or a plane, named
  as a length to a face names it ([Length to a face](#length-to-a-face)).
- `members`: profiles cut to length, each with its `end`. Left out, it is the
  end whose cut changes the length less, of those that can be cut.
- `gap`: the room left between the ends and the face, square to it, zero or
  more; left out, 0. Beside a component it is what the gap of a
  [cope](#copes) is.

The answer has `ends` (`component`, `name`, `end`, `from_length`, `length`,
`angle` from square, `from` and `point`: where the profile's axis ended and
ends, `outline`: the four corners of its section's box on the cut, `coped`:
a cope of the end is taken off), `count` and, when a connection could not
follow, `warnings`. One undo step, `Trim/Extend <name>` or `Trim/Extend
x<n>`: when one profile cannot be trimmed, none is.

**The query `build_trims`** gives the design's trimmed ends as `trims`
(`component`, `end`, `to`, `gap`). With `to`, `members` and `gap` it also
says what `build_trim` would do and changes nothing: `ends` as above, and
`problems` (`component`, `problem` in words; `component` null when it is
about the face or the gap).

**It follows.** The cut is measured at every evaluation, from the face as it
is then and from how the profile lies: when the face moves or turns, the
profile's line moves, or the profile is turned or moved, the end is on the
face again, or its gap off it. The length, the angle and the direction of the
cut follow with it, and so do the cut list and the profile's connections.

- A profile along a sketch line or an edge is trimmed at either end. Its
  [edge_frame](#edge_frame) keeps `start_trim` (end A) or `end_trim` (end B).
  A joint condition of that end is taken off.
- Any other profile is trimmed at the end its joint does not hold, one
  without a joint at its end B. Its length becomes a
  [bound_length](#bound_length) to the face, with `trim`.
- What a trim follows comes before it in the timeline: a profile placed before
  the component with the face moves to after it, with what reads the profile.

**What ends it.** The end then stays as it was cut last, until it is changed:

- `build_edit` with that end's `ends`, a joint's condition, a shared miter or
  a cope for it, or for a profile that is not along a line its `length`;
- deleting the face, or the component it is of.

`build_edit`'s `flip` of a profile along a line keeps the trim, at the end
that now has the other letter. Deleting the operation (`kind` `ends`,
`detail` `trim`, [Deleting Build operations](#deleting-build-operations))
leaves a square end.

**Refused, in words:** a face that is not flat; a face the profile runs along,
or meets at more than 89 degrees from square; a face at or behind the other
end, or one that cuts through that end; a face of the profile itself, or one
that follows from it (a cycle); a length the profile is not made in; the end
the profile is placed by; an end with an end cap, a plate or another
component on it; a profile with others standing on it at its End A, whose
places are measured from there; a tilted profile, one of a spacing set, one
placed several times, and a timber frame's member.

**The features.** An end's trim is the face and the cut:

```json
{"type": "edge_frame", "edge": {"sketch": "F3", "curve": "c4"},
 "end_trim": {"occurrence": "O1", "geometry": {"body": "F2.b0", "face": "F2:side(c7)"},
              "cut": {"member": {"section": [-20, 20, -20, 20], "mount": {"linear": [[1, 0, 0], [0, 1, 0], [0, 0, 1]], "translation": [0, 0, 0]}},
                      "gap": 2, "angle": 0.6435, "turn_angle": 0, "low": -20},
              "offset": 35}}
```

- `member`: the box of the profile's uncut section in its own coordinates
  (`[x min, x max, y min, y max]`, mm) and the frame it is placed by.
- `angle` (from square), `turn_angle` and `low` are reference parameters the
  feature measures. The cut leans in the section's direction +y turned by
  `turn_angle` about the profile's z; `low` is where its long point is along
  that direction. The profile's `derived_part` names the three in its `ends`
  (`{"angle", "turn_angle", "low"}`), in place of a `tilt`.
- `offset`: where the long point is, measured from the line's end as `start`
  and `end` are. `start` or `end` keeps that value when the trim ends.
- A `bound_length` with `mode` `to_face` takes the cut alone as `trim`; its
  `add` is not used then.

`build_parts` gives a profile with a trimmed end `trims` (`{"a", "b"}`: `to`
and `gap`, or null). `ends` there and in `build_cut_list` have `turn_angle`
(radians, about the profile's z from its +X tilt) for a cut that leans along
neither side of the section; `tilt` is then the nearest of the four. The cut
list's `length` of such a profile is the one to saw: its longest side.

Code: `core/model/src/features/end_trim.rs`,
`core/model/src/document/end_trims.rs`, `core/model-build/src/trim.rs`,
`core/model-api/src/build_trims.rs`; tests
`core/model-tests/build-frames/src/trim_tests.rs`, `cli.build_trim` and
`cli.build_trim_reported`.

## All welds of a frame

`build_weld_frame` welds a frame in one step: a Weld feature wherever two
of its members, base plates, end plates, splice plates, gussets and end
caps meet.

```json
{"cmd": "build_weld_frame", "members": ["C2"], "frame": true}
{"cmd": "build_weld_frame", "members": ["C2", "C3", "C4"], "size": "3 mm", "bead": "cosmetic",
 "process": "135", "length": 30, "pitch": 80}
```

- `members`: members of the frame, or the component of a frame along
  sketch lines, which stands for all of them. `frame`: the whole frame
  they are in, with every member that touches it or that a plate joins to
  it. A plate or a cap stands for its member; the members' plates and caps
  are always with them.
- A corner between two parts takes a **fillet**, an edge where both end
  flush (also a miter) a **groove**.
- `size`: the welds' size; left out, each joint's from its thinner wall:
  0.7 times it, 2 mm at least, to the nearest 0.5 mm.
- `bead` (`solid`, the default, or `cosmetic`), `process`, `length` and
  `pitch` (intermittent welds) are the same for all. Grooves are always
  cosmetic: a solid one would cut its two components. That is said in
  `warnings`.
- **Left alone**: a pair of parts that has a Weld already, and the two
  sides of a bolted joint (an end plate with holes and what it is bolted
  to, a splice plate with holes and its members).
- **Left out**: parts that meet but cannot be welded, each with the
  reason; the others are made. A cope with a gap over 0.01 mm leaves its
  parts apart, and is left out with that reason.

Each weld is an ordinary Weld feature of the Build host's component that
follows its parts; together they are one folded timeline group (`<frame>
Welds`, else `Welds`) and one undo step, `Weld Frame`.

The answer: `welds` (`uid`, `kind`, `components`, `size`, `length`),
`count`, `group`, `welded` and `bolted` (how many pairs were left alone),
`left_out` (`components`, `names`, `reason`) and `warnings`. Nothing to
weld is refused in words. The query `build_frame_welds` with `input` (the
same fields) tells the same without changing the design, each weld with
its `lines` (points in the design's coordinates), and a refusal as
`problem`.

Code: `core/model-build/src/frame_welds.rs`,
`core/model/src/features/weld/between.rs`; tests
`core/model-tests/build-frames/src/frame_weld_tests.rs`.
