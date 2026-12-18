<!-- SPDX-License-Identifier: MIT -->
# Completeness check: the topic `build`

The rewrite of `core/model-api/src/reference/build.md` (mitcad#5308, phase
B of mitcad#5290) against the file as mitcad#5291 moved it (the base:
`build.md` at 478ad09e63, rebuilt from `dev` at eb8a478211) and the other
topics' fragments of this topic's names (`owners.tsv`).

## How it was made

1. The old sections were put in a new order, verbatim; no text was
   written over in this step. Each old section is in the new file as the
   table below says.
2. Ticket numbers were taken out of headings and text by pattern
   (`(mitcad#N)`, `mitcad#N, `, `, mitcad#N`, `GitHub mitcad/Mitcad#N`);
   the places where that left a broken sentence were mended by hand.
3. Every other change is one of the edits listed under *Edits* below:
   a history sentence dropped or said as the rule that holds, a fragment
   merged into its entry, a contradiction decided by the code.
4. Check: every non-blank line of the old file, with its ticket numbers
   taken out the same way, is a line of the new file, except 274 lines;
   each of those is a line an edit below changed (a script compared the
   two line sets).

## The entries

Each name `owners.tsv` gives this topic has one main entry in `build.md`:

| Name | Kind | Main entry |
|---|---|---|
| `build_place` | command | row of *BUILD: profile assemblies > Commands*, with *Placement* and the sections the row links to |
| `build_edit` | command | row of *Commands* |
| `build_connect` | command | row of *Commands* |
| `build_panel` | command | row of *Commands* |
| `build_remove` | command | row of *Commands* |
| `build_upgrade` | command | row of *Commands* |
| `build_end_cap` | command | *End caps* |
| `build_panel_joint` | command | row of *Panel joints* |
| `build_swap_fasteners` | command | *BUILD: choosing and swapping fasteners* |
| `add_casework` | command | row of *Casework*, with *A cabinet's drawers* and *Hinges and drawer slides* |
| `set_body_grain` | command | row of *A body's grain direction* |
| `build_preview` | query | row of *Queries* |
| `build_parts` | query | row of *Queries* |
| `build_junctions` | query | row of *Queries* |
| `build_end_meets` | query | row of *Queries* |
| `build_cut_list` | query | row of *Queries*, with *The cut list* |
| `build_host` | query | row of *Queries* |
| `build_end_caps` | query | *End caps* |
| `derived_part` | feature | *derived_part* |
| `bound_length` | feature | *bound_length* |
| `edge_frame` | feature | *edge_frame* |
| `end_cap` | feature | *End caps* |
| `wood_joint` | feature | *Wood Joint*, with *Wood joints between placed members* |
| `mortise_tenon` | feature | *Mortise and Tenon*, with *Wood joints between placed members* |
| `panelize` | feature | *Panelize*, with *Panelize's Sheet Parts* |
| `cell_grid` | feature | *Cell Grid* |
| `build_mount_shaft_preview` | query | not here: its entry is `linked-designs.md`, "`build_mount_shaft_preview` (query)", beside its command `build_mount_shaft` (Mount Component). `owners.tsv` named no section for it; it now names that one and the topic `linked-designs` |

`owners.tsv` gave `build_place` to `parameters`, because the first table
row of the old reference that named it was a row of *Options of inserted
components* (its `part.parameters`). That row is merged into the
`build_place` row here and replaced there by a sentence that links to it;
`owners.tsv` now gives `build_place` to `build`.

Each command and query row lists every field and every answer field the
old fragments gave the name, with a link to the section that says more
(the rows of `build_place`, `build_edit`, `build_connect`, `build_preview`,
`build_parts`, `build_junctions` and `build_cut_list` gathered fields
that only the sections told before: `to`, `lie`, `along`, `lines`,
`spacing`, `grade`, `frame`, `cuts`, `edge_banding`, `slot`, `count`,
`side`, `end`, `joint`, `faces`, `set`, `allowance`, `prices`, `welds`,
`closing`, `points`, `parallel`, `sheets`, `plates`, and the answer fields
of each).

## Old sections and where they are

| Old section | New place |
|---|---|
| Casework | *Casework* |
| Panelize's Sheet Parts | *Panelize > Panelize's Sheet Parts* |
| A cabinet's drawers | *Casework > A cabinet's drawers* |
| Panel joints' volumes on the geometry kernel | *Panel joints*, its last paragraph (the test on the geometry kernel) |
| BUILD: a connector's fasteners in its holes | *BUILD: profile assemblies > A connector's fasteners in its holes* |
| Rough sizes and costs in the cut list | *BUILD: profile assemblies > The cut list* (*Rough sizes*, *Costs*, the example, the MDF sheets, code and test) |
| A connector's side and slot: Flip and Slot | *BUILD: profile assemblies > A connector's side and slot: Flip and Slot* |
| Wood grain in the view and edge banding | *Panels in the cut list and wood grain > A panel's grain in the view and edge banding* |
| Casework's hinges and drawer slides | *Casework > Hinges and drawer slides* |
| Cuts that keep a solid inside the tool, and thin walls along it | the same heading, near the end (not a BUILD subject: see *Not this topic's*) |
| BUILD: profile assemblies, its Sources, derived_part, bound_length, Placement, Commands, Queries | the same headings |
| Classes (profile assemblies) and Classes (timber construction) | one *BUILD: profile assemblies > Classes*, with the class sentences of *BUILD: timber frames* and *BUILD: choosing and swapping fasteners* |
| Length to a face, Along sketch lines, Joint conditions, End caps | the same headings |
| BUILD: timber construction and its subsections | the same headings, without ticket numbers (*Members along an edge*, *Frames of members*, *Resting, lying as the host, typed corners*) |
| Lists | *Lists* keeps the answers of `build_parts`, `build_junctions`, `build_place` and `build_edit`; its `build_cut_list` items are in *The cut list* |
| BUILD: timber frames | the same heading (its cut list paragraph is also summed up in *The cut list*) |
| BUILD: choosing and swapping fasteners | the same heading |
| Mortise and Tenon, Panelize, Cell Grid, Wood Joint, Wood joints between placed members, Panel joints, Panels in the cut list and wood grain, A body's grain direction | the same headings |
| BUILD: a part's automatic name | *BUILD: profile assemblies > A part's automatic name* |
| BUILD: drags and travel limits | *BUILD: profile assemblies > Drags and travel limits* |
| BUILD: profiles in parallel | *BUILD: profile assemblies > Profiles in parallel* |
| BUILD: carriages that move together | *BUILD: profile assemblies > Carriages that move together* |
| A slot's floor rounded past a wall low over a stretch | the same heading, at the end (not a BUILD subject: see *Not this topic's*) |

## Fragments in other topics

| File, section | What it said | Now |
|---|---|---|
| `parameters.md`, *Options of inserted components* | a `build_place` row: `part.parameters` beside `part.config`, the command's own `parameters` win, the cut length is `length`'s | in the `build_place` row; the row there is replaced by a sentence linking to *Commands* |
| `parameters.md`, *Options of inserted components* | `derived_part.parameters`: a number (mm or rad), a text or any expression in the source parameter's unit | in *derived_part*, *Values*; there a link to *derived_part* |
| `linked-designs.md`, *Library designs of several parts* | `derived_part`'s `bodies`: the part's bodies only | in *derived_part*, *Bodies* (with the warning and the failure that section gives, and the joint frames of the feature's module comment); there the mention links to *derived_part* |
| `solid-features.md`, *The `welds` query* | `build_cut_list` takes `"welds": true` | in *The cut list* and the `build_cut_list` row; the sentence there, which tells `parts_list` too, links to *The cut list* |
| Other `owners.tsv` rows of this topic's names in other topics (`core.md`, `assemblies.md`, `linked-designs.md` Mount Component and Convert to Features, `drawing-annotations.md`, `holes-machine-elements.md`, `solid-features.md`) | mentions in the course of another subject (a removal that `build_remove` also does, a list of command names, a link that is already there) | left as they are: they describe their own subject, not the name |

## Edits

Each line: the old text (shortened) → the new one, and why. "History"
is a sentence about an earlier state, dropped or said as the rule that
holds.

### Intro, Sources, derived_part, Placement

- (new) a paragraph after the title saying where each kind of entry is.
- "What is new is a part's source" → "BUILD adds a part's source": history.
- "A source that no derived part uses any more" → "uses": history.
- derived_part step 2 adds "(with `bodies`, only those)"; a paragraph
  that a part inserted with options is a derived part too, from
  *Options of inserted components*: merged.
- "`parameters` take lengths (a number is millimetres). A length outside
  the build block's limits is a warning..." → *Values* bullet:
  contradiction 1 below; the warning kept.
- *Bodies* bullet: merged from `linked-designs.md` and the feature's code.
- "Look and material (mitcad#478, #1817)" → "Look and material"; "A part
  of a design saved without it gets it when the design opens" → "A part
  without them gets them when the design opens": history, the rule kept.
- "a component set to `part` still sends its parts up" → "sends": wording.
- "A design saved with the absolute override (`frame_override.origin`,
  before mitcad#2286) opens unchanged and keeps it until the part's next
  placement edit" → "On a plane or a planar face, an override in the
  host's coordinates (`frame_override.origin`, as a design may hold it)
  is read as it is and kept until the part's next placement edit":
  history, the rule kept.
- "(*BUILD: a part's automatic name*)", "(*BUILD: drags and travel
  limits*)" (three places) → links to the renamed sections.
- "from end A the offset is to the new part's near face (mitcad#394): `tx`
  is ..." lost its colon to the ticket pattern; mended.

### Commands, Queries, junctions, connectors

- Rows: see *The entries*; ticket numbers out; "commands.md *Panels in
  the cut list and wood grain*" → a link; `build_upgrade`'s "whose source
  now lists hole frames" → "its source lists hole frames for": history.
  `build_cut_list`'s `other` said as what the code gives (the parts list's
  rows of everything not in `rows`, `sheets` or `plates`,
  `core/model-api/src/build.rs` `build_cut_list_json`).
- "else the nearest slot as before" → "else the nearest slot": history.
- "a shared mitre needs offset 0" → the code's words, "a shared miter
  needs offset 0: the outer corners meet only there"
  (`core/model-build/src/place.rs:2395`).
- "Designs made before simply rebuild with this rule." dropped: history.
- "(mitcad#487)" after the spacing set's shape: ticket number.
- "A part of no such section is found by its box, as before" → "...by
  its box": history.
- "(commands.md, *BUILD: a connector's fasteners in its holes*)" → a link.
- "those without it were placed by the first rule" → "are placed":
  wording; "(one moved along its slot since stays)" → "(one moved along
  its slot stays)": wording.
- "as the rule placed it before mitcad#2001 (its shank out of the
  profile...)" → the joint's state alone, without "before": history.

### The cut list, Classes

- "Step 5 of mitcad#2604: `build_cut_list` (commands-2.md, *Lists*) takes
  two more fields; without them it answers exactly as before." dropped:
  history; the two fields are bullets of *The cut list*.
- "The sheets' and timber rows' volume and board feet were there already
  (*Panels in the cut list and wood grain*)" dropped: history; the fields
  are in *Panels in the cut list and wood grain* and *The cut list*.
- "The parts library also gains an MDF sheet" → "The parts library has
  MDF sheets": history.
- "A `rough` size (`allowance`) starts from `cut_width` and `cut_height`"
  (edge banding) is also said in *Rough sizes*.
- "`build_cut_list` (a design without timber answers exactly as
  before)" → "The fields below for timber, profiled boards, rough sizes,
  costs and welds are added only when the design has such parts or the
  query asks for them": history said as the rule.
- The Classes of profile assemblies and of timber construction, and the
  class sentences of `build_frame` ("class `remote`"), of a frame's
  `build_edit`, of a set's `build_edit` with `spacing.fastener` and of
  `build_swap_fasteners` → one *Classes*; "with a part, as before" →
  dropped, the classes said: contradiction 2. Added from the code: the
  classes of `build_upgrade`, `build_end_cap`, `build_panel_joint`,
  `add_casework`, `set_body_grain` (`core/model-api/src/classes.rs:207,
  590, 674, 684, 781`).

### Joint conditions, parallel, drags, carriages, names, holes, Flip and Slot

- "left out the one that runs through now" → "...runs through there":
  wording (the present state, not history).
- "A miter set before mitcad#2234 keeps its angle and tilt until its
  condition is set again" → "so does a miter whose cut is a stored angle
  rather than the edge frame's (as a design may hold it) until its
  condition is set again": history, the rule kept.
- "`mitre` for an end cut before the conditions were kept" → "for an end
  that has a cut but no kept condition": history, the rule kept.
- "ends no longer meet ... An end that keeps none is found as before" →
  "ends do not meet ... found as *Ends that meet* finds it": history.
- "side and end placements as before" (parallel's tests) → "beside
  them": history.
- "(GitHub mitcad/Mitcad#411)", "(GitHub mitcad/Mitcad#575)": ticket numbers.
- "(the automatic ones of mitcad#2030 and a rename)" → a link to *A part's
  automatic name*; "A design saved before keeps its joints' `Joint<n>`
  names" → "A joint named `Joint<n>` keeps that name": history, the rule
  kept.
- "(*BUILD: carriages that move together*)", "(*BUILD: drags and travel
  limits*)" → links.
- Automatic name's tests: "a design saved before" → "a design without
  `named_after`": history.
- Holes: "(a design made before the library listed them, with a
  warning), puts its hardware on the face frame as before" → "(with a
  warning), puts its hardware on the face frame": history.
- `build_upgrade`'s last step: "its source now lists hole frames for
  (placed before the library listed them ...) gets them ... as
  `build_connect` puts them now" → without "now" and "before"; "A design
  saved after it keeps its fasteners" dropped: history (a second upgrade
  changing nothing is kept).
- Flip and Slot: "Its default no longer depends" → "does not depend";
  "as before" dropped; "takes two more fields (the junction's other
  fields as before; ...)" → "takes two fields for it (...)"; "where it
  now stands" → "where it then stands"; "beside its fields before" →
  "beside a connector's other fields": history.

### Timber construction, timber frames, fasteners

- Intro: "(mitcad#478)"; "the slot path ... is unchanged: no field below
  is needed for it" → "the slot path ... needs no field below": history.
- "(the timber's end grain, mitcad#484)": ticket number.
- "A side with a slot frame takes the slot as before" → "takes the slot".
- "(mitcad#2200, *Joint conditions*)" → a link.
- "lays the set out again from the members' places now" → "from where
  the members are"; "`cuts: refit` ... from where the members are now" →
  "are at that moment": wording.
- Pickers: "a junction without `wood`, as before" → "is offered what fits
  a slot junction": history said as the rule.
- Frames of members: "Without `lie` (Profile) the placement is as
  before" → "is a profile's"; "a square section, or a slot profile, is
  placed as before" (twice) → "placed without the turn"; "the slide along
  the side and its offsets are as before" → "are a side placement's";
  "(its `relative` one, mitcad#2286; `frame_override.origin` in older
  designs)" → "(its `relative` one, or `frame_override.origin` where a
  design holds that)"; "stands on its end as before" → "stands on its
  end": history.
- Timber frames: "(mitcad#479)", "(mitcad#510)", "(mitcad#524: ...)":
  ticket numbers, two left a broken colon, mended; "(left out: `lapped`,
  as walls saved before it keep their corners)" → "left out: `lapped`";
  "`true` or left out (as walls saved before keep)" → "`true` or left
  out"; "Plates no longer than the timber's longest stay one piece, as
  before" → "A plate no longer than the timber's longest stays one
  piece"; "so a top plate still leads the frame" → "leads"; "where its
  plates end now" (twice) → "where its plates end"; "the answer's
  `components` lists the parts as before" → "lists the parts"; "**Frames
  saved before** keep their members flat in their host and load and edit
  unchanged ... Only a new frame is made as a component" → "**A frame
  without its own component** (a lead whose `framing` has no `component`)
  keeps its members flat in their host ... `build_frame` always makes a
  frame's component"; "the stock is worked out over all of them as
  before" → "over all of them"; "that can no longer be laid out" →
  "cannot be laid out"; "A refused preview still answers" → "answers":
  history said as the rules that hold.
- Fasteners: the class sentences → *Classes*; "what removes or lists it
  finds it as before" → "finds it where it was": history.

### Casework, panels, grain

- Casework: "(mitcad#2604, step 3; ..." → the code's path only; "Step 3
  of mitcad#2604: `add_casework`'s cabinet takes `drawers` ... (section
  *Casework*)" → without the step; "Step 3 of mitcad#2604, a follow-up of
  [Casework](#casework). `add_casework` takes two more fields" →
  "`add_casework` takes `hinges` and `slides`"; the links to the old
  hinges section and "(section *A cabinet's drawers*)" → links to the new
  headings: history and ticket numbers.
- Panel joints: "(mitcad#2604, step 2; ..." → the path; "(other members
  in two occurrences get a `wood_joint` feature, mitcad#2825)": ticket
  number; "Step 2's test of `build_panel_joint` (section *Panel
  joints*):" → "The test on the geometry kernel:".
- Panels in the cut list: "(mitcad#2604, steps 4 and 5; ..." → the path;
  "the panels are no longer among `other` (the parts list still lists
  them)" → "are not among `other` (the parts list lists them)";
  "(mitcad#1552)": history and ticket numbers.
- Grain in the view: "Steps 4 and 5 of mitcad#2604, a follow-up of ..."
  dropped; "(mitcad#4366, commands-2.md [A body's grain direction])" →
  the link; edge banding's "a design with it does not open in versions
  before it" dropped: history (about older versions, not this one).
- A body's grain direction: "mitcad#4366 (`.../body_grain.rs`): the way"
  → "The way"; "gives it as `grain` as before" → "gives it as `grain`";
  "A design with it does not open in versions before it" dropped:
  history.

### Wood Joint, Mortise and Tenon, placed members, Panelize, Cell Grid

- "(mitcad#2604, `.../wood_joint.rs`)", "(mitcad#1012, ...)",
  "(mitcad#1063)", "(mitcad#2825)", "(mitcad#4323: members ...)": ticket
  numbers.
- Wood Joint's refusals: "The second round's kinds add:" → "for the
  shaped kinds also": history (the shaped kinds are named in its code
  paragraph).
- Mortise and Tenon: "a definition without `count` (every design saved
  before it) is the single tenon as before" → "is the single tenon":
  history, the rule kept.
- Placed members: "Both paths are left out (empty) for bodies of the
  feature's own component, as before" → without "as before".
- Panelize: "(mitcad#2005, GitHub mitcad/Mitcad#423)": ticket numbers.
  Sheet parts: "a Panelize saved before (or added without it) makes plain
  bodies, as it did" → "the Panelize makes plain bodies"; "(mitcad#3471,
  `DocState::panel_rules_going`)" → the code name; "part is no longer a
  valid sheet" → "is not a valid sheet" (the warning's own words stay):
  history.
- Cell Grid: "(mitcad#2238)", "(mitcad#4775)", "(mitcad#4869)": ticket
  numbers; "at most 1000 cells (250 before mitcad#4775; ...)" → "at most
  1000 cells (...)": history; "`keepout_clip` (none: as `clip`, so designs
  without it are unchanged)" → "(none: as `clip`)": history; the timing
  note's "a plate like the report's" → "a plate of about 700 to 1000
  cells".

### Not this topic's

Two old sections of `build.md` describe no BUILD name: *Cuts that keep a
solid inside the tool, and thin walls along it* (a cut's fuzzy retries,
solid features) and *A slot's floor rounded past a wall low over a
stretch* (`fillet`, dress-ups). They stay at the end of `build.md`,
current behaviour only, until a follow-up moves them:

- Cuts: "(as one with unused faces or new internal edges, mitcad#2094
  and mitcad#2756)" → "(as one with ... does)"; "fuzzy values, as above"
  and "(`Kernel::cut_within`, above)": "above" pointed into another old
  file, dropped; "the fuzzy value taken is now the smallest" → "is the
  smallest"; "stands, as before" → "stands"; "Found on an imported tube
  end cap: ... The exact cut kept ... (the item fell back with "the
  extrusion does not cut into any participant body")" → "An example, an
  imported tube end cap: ... The exact cut keeps ..." without the fallback
  of the fixed bug; "(mitcad#4015)": ticket number; "the same file, so
  one row" dropped (a note about the row file's history).
- Slot floor: "The space that the rounding was cut by above the pocket
  floor's plane ran on ... a step out of the wall, 0.084 mm wide at a
  radius 1 mm above the low wall's height and 0.305 mm at 2 mm above it
  (GitHub #799)" dropped: the fixed bug; its rule is kept ("so that the
  rounding is not cut off flat at the pocket floor's level along the
  higher wall"); "that space is now parted" → "is parted"; "A narrow face
  that ends at its far edge all along (the cases before) is cut as before"
  → "... is cut without that parting"; "the body as before the edit" →
  "as it was before the edit".

## Contradictions decided by the code

1. **`derived_part`'s `parameters`.** `build.md` (*derived_part*):
   "`parameters` take lengths (a number is millimetres)";
   `parameters.md` (*Options of inserted components*): "a number (mm or
   rad), a text (a text option's) or any expression, in the source's
   parameter's unit". The code reads each value as a text when its
   parameter is a text, else as a number in the parameter's unit, and
   keeps a value bound to the design's parameters from the source's rules
   (`core/model/src/features/derived_part.rs`, the values loop of the
   evaluation, about line 736: `PartValue::Text` / `PartValue::Number`,
   `part_options::is_bound`; the module comment, lines 22 to 27). The
   entry says so.
2. **The class of `build_edit` and `build_connect`.** *Classes*:
   "`build_edit`, `build_remove` and the queries are class `model`";
   *BUILD: timber frames*: "`build_edit` with `frame` is class `remote`";
   *BUILD: choosing and swapping fasteners*: "`build_edit` with
   `spacing.fastener` is class `remote`"; timber's *Classes*:
   "`build_connect` with `joint` is class `model`; with a part, as
   before". The code: `build_edit` is `Model`
   (`core/model-api/src/classes.rs:200`), `Remote` with an object
   `frame` or an object `spacing.fastener` (`command_class_with`, about
   lines 1457 and 1473); `build_connect` is `Remote` (line 198), `Model`
   with `part.source` or an object `joint` (about lines 1440 and 1448).
   The one *Classes* says that.
3. **The refusal of a shared miter at an offset.** *End placements*
   quoted `a shared mitre needs offset 0`; the code says `a shared miter
   needs offset 0: the outer corners meet only there`
   (`core/model-build/src/place.rs:2395`). The entry quotes the code.
4. **`build_cut_list`'s `other`.** The row: "the parts list's rows for
   everything else"; *Panels in the cut list* and *End caps*: panels and
   caps are not among `other`. The code drops from `other` every row of a
   component the cut list lists (`core/model-api/src/build.rs`,
   `build_cut_list_json`: `list.cut`) and answers `plates` (and the
   panels' `sheets`) beside it. The row says "of everything not in
   `rows`, `sheets` or `plates`".
