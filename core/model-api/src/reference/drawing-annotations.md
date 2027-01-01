# Drawing annotations

The model API reference of drawing dimensions, hole callouts, tables, leaders, title blocks and the look of annotations. [README.md](README.md) lists every topic file.

Each command and query of this topic has one entry, a heading with its
name: [`add_annotation`](#add_annotation), [`edit_annotation`](#edit_annotation),
[`delete_annotation`](#delete_annotation), [`annotations`](#annotations-1),
[`next_datum_letter`](#next_datum_letter),
[`geometric_characteristics`](#geometric_characteristics),
[`set_annotation_text_height`](#set_annotation_text_height),
[`annotation_text_height`](#annotation_text_height) (the model's
annotations); [`add_drawing_annotation`](#add_drawing_annotation),
[`edit_drawing_annotation`](#edit_drawing_annotation),
[`delete_drawing_annotation`](#delete_drawing_annotation),
[`propose_drawing_welds`](#propose_drawing_welds),
[`drawing_pick`](#drawing_pick), [`drawing_snap`](#drawing_snap),
[`drawing`](#drawing) (a drawing's annotations, picks and sheets);
[`edit_drawing_sheet`](#edit_drawing_sheet),
[`edit_drawing_title_block`](#edit_drawing_title_block) (sheets and title
blocks); [`sheet_metal_list`](#sheet_metal_list). The sections before
the entries say what the entries share: the annotations' fields, the
picks on a drawing's views, the annotation types and how they are drawn.

## Annotations

Dimensions and leader notes kept in the design
(`core/model/src/document/annotations.rs`, `core/model-api/src/annotations.rs`,
`iso286.rs`), grown from the [measurement objects](construction-measure.md#measurement-objects):
every measurement object is an annotation and the measurement commands are
short forms of these. ISO 129 style and millimetres. An annotation is a
dimension (`kind` one of the measurement kinds), a leader note (`kind`
`note`), a datum label (`datum`), a feature control frame (`frame`)
([Datums and feature control frames](#datums-and-feature-control-frames)),
a hole callout (`hole_callout`, [Hole callouts and the reference
look](#hole-callouts-and-the-reference-look)), or a material or process
note (`material`, `process_note`: [Material and process
notes](app-and-agents.md#material-and-process-notes)). It has the
measurement's `name`, `color`, `visible` and picks (`a`, `b`), and:

| Field | Meaning |
|---|---|
| `number` | its own number in the design, given when it is added and never again: what a [link of the Notebook](app-and-agents.md#notebook) names, and what the view shows with `shows` `number`. Read only. |
| `shows` | how the model shows it: `full` (the default), `name` (its name at its place) or `number`; `visible` false hides it. |
| `group` | a group's name (`Manufacturing`), trimmed; left out for none. The application shows and hides a group at once and snapshots one. |
| `plane` | the plane it lies in: `{"normal": [x, y, z]}` (a direction in the first pick's own coordinates, so that it turns with the pick's occurrence; a length's plane is turned square to its ends), with `"x"` for a note or a diameter (the direction its text runs along, likewise), or `{"pick": <pick>}`, a planar face or a datum plane it lies parallel to and follows. Left out: chosen from the picks — a length's plane is square to the coordinate axis least along it (Z, then Y, then X), or, where a planar face at a pick holds the length and is not parallel to that, the face's nearest it; a note's is its face's plane (else XY). A radius and an angle lie in the plane of their circle or rays and take no `plane`; a diameter does too unless it has one, which is its leader's (one added in a view takes the view's: a leader from outside with its text level in that plane). |
| `line_offset` | a length's dimension line from its ends, mm, signed across the ends in the plane; left out, outside its bodies' extent in the plane ([Annotations' look](#annotations-height-colour-and-placement): 6 text heights past the bodies, stacked outside parallel lines; without a body, a quarter of the length, at least 1 mm); an angle's arc radius, more than 0 (half the distance from the corner to the nearer pick's point, else five text heights). None for a radius, a diameter or a note. |
| `text_offset` | `[along, across]`, mm in the plane: a dimension's text from its default place (the dimension line's middle; a circle's one and a half radii out along `across` of its axis, at least three text heights past its rim; outside an angle's arc's middle, its near edge 1 mm clear of the arc); a note's (a datum's, a frame's, a hole callout's) text from its arrow's point (four and three text heights when left out). |
| `format` | a dimension's `{"decimals"` (0 to 6; up to three without trailing zeros when left out), `"prefix"` (in place of the kind's: `Ø` for a diameter, `R` for a radius; `""` for none), `"before"`, `"after"` (own text, e.g. `4 x`, `THRU`), `"replace"` (a text in place of the value and its tolerance), and the length display of [Drawing settings that annotations follow](#drawing-settings-that-annotations-follow) (`length_display`, `fraction_precision`, `alternate_units`)`}`; left out when all are defaults. |
| `tolerance` | a dimension's `{"type": "symmetric", "value"}` (±), `{"type": "deviations", "upper", "lower"}` (signed, upper more than lower), `{"type": "limits", "upper", "lower"}` (the same deviations written as the largest and smallest size), or `{"type": "fit", "code", "deviations"}` (an [ISO 286 code](#iso-286-fit-codes) on a length, `H7` a hole's, `g6` a shaft's, of the size as written (its range by the value rounded as shown) — a radius' of its diameter's size, with half its deviations; `deviations: true` writes them in brackets); millimetres for lengths, degrees for angles. |
| `text` | a note's text, lines split at `\n`. `{Mass}`, `{Material}` and the other properties, and `{param:width}`, are filled in as on [drawings](parameters.md#properties-in-drawings-notes-and-texts), with the component of the note's pick; `label` has the words as shown, `text` as written, and `label`'s `warning` names a parameter that is not there. |
| `at` | a note's, a datum's, a frame's or a hole callout's point as picked, in the pick's own (its component's) coordinates: the arrow follows the pick's occurrence and stays on the pick when the model changes ([A leader's point on edited geometry](#a-leaders-point-on-edited-geometry)). |
| `letter` | a datum label's letter ([Datums and feature control frames](#datums-and-feature-control-frames)). |
| `frame`, `on` | a feature control frame's tolerance, and the dimension or hole callout (its name) it stands under instead of a leader. |

**Checked.** A note points at one pick, which gives it a point (a body
picked without `at` gives none), and needs a text; it has no format or
tolerance, a dimension no `text`; a note stays a note and a dimension a
dimension (a datum, a frame and a note keep their kind: `a frame stays a
frame, a dimension a dimension`). A fit code is a length's (`a fit code
is a length's tolerance`); codes not covered are refused with the
reason. Other picks or another kind draw the dimension afresh (its places
back to the defaults; between an angle and a length its tolerance
dropped too, here and in `set_measurement_kind`); picks whose kind is gone
take their first (as `add_measurement`'s default). Another first pick
drops a `plane` direction and a note's `at` (kept in the old pick's
coordinates) unless given anew; a note edited so must still give a point,
as when added. Errors besides the measurement's: `the plane: its pick is
not there: …`, `the plane: its pick is not a planar face or a datum
plane`, `the note's pick has no point to point at: …` (a body picked
without a point).

**Broken and rolled back.** A broken annotation is a warning: its entry
in the `annotations` and `drawing` queries has `level` `warning` and a
`notices` entry about it, its `error` the reason; one laid out with a
caveat (`warning`) likewise. An annotation whose picks name a feature
after the timeline marker (its picks, its plane's pick and, for a frame
under a dimension, that dimension's picks: its `features`) and whose pick
is not there is rolled back with the marker, as those features are (a
sketch edited rolls the timeline back to it): `rolled_back: true`, no
warning; it comes back when the marker does. With the marker at the end
nothing is rolled back (`Document::annotation_rolled_back`).

**The file.** While every annotation has only the fields of the
measurement objects (a dimension's `name`, `kind`, `color`, `visible`,
`a`, `b`) they are written as `measurements`; once one has another
field, all are written as `annotations`. Both are read. `number` and
`shows` are kept with the Notebook's entry of the file, so that a version that
does not know them reads the annotations as before. A file with one
datum letter on two labels is refused on load as an edit would refuse it
(`annotations[1]: datum A is lettered on DatumA and on DatumB`). The
application's Keep stores a `plane` and the places from the view.

Tests: `core/model-tests/analysis/src/annotation_tests.rs` (added with a
group, format, tolerance and places, the stored form and reading back,
refused fields; older files' `measurements` opened unchanged in value,
written so while they need nothing more, both lists read; a note on a
component's face following its occurrence, a body without a point
refused; a view seen along a length; a length's drawing in its plane, its
text and line moved, following a parameter, back to the defaults, a
picked plane and a broken one; fit codes'
deviations and the size range; several edited, undone, renamed, given
other picks and deleted as one step; how an annotation is shown and its
number saved and read back; a note's properties filled in),
`api::annotations::tests` (values, prefixes, decimals, own text and every
tolerance in words, with their own decimals, a radius' fit; the layouts
of a length, a circle, an angle and a note), `document::annotations::tests`
(checks of fields, older measurements read and written the same).

### `add_annotation`

| Command | Fields | Result |
|---|---|---|
| `add_annotation` | `a`, `b`, `kind` (as `add_measurement` chooses it when left out; `note` when a `text` is given; `datum` when a `letter` is given; `frame` when a `frame` is given; `hole_callout`, `material` and `process_note` only when given), `name` (the kind's next free one: `Distance1`, `Note1`, `DatumA`, `Frame1`, `HoleCallout1`), `color` (`#rrggbb` or `auto`, the default), `group`, `visible`, the fields of [Annotations](#annotations), `view`, `preview` | `name`, `kind`; undo step `Add Distance1`; with `preview`, the annotation it would add, nothing stored |

- **A view's suggestion.** `view` is `{"direction"` (the way the view
  looks, from the eye), `"up"`, `"pixel"` (taken and not used)`}`: what
  the command leaves out is placed as it was seen — a note's plane square
  to the view (its text along the view's right); a length's plane a plane
  of its part: of the planar faces at its picks that hold it (a face
  picked and the faces it meets, the faces of an edge or a vertex) and
  the coordinate planes turned to hold it, the one most facing the view
  (seen along the length, closer than 1e-6, the one most square to the
  view's up), its normal towards the eye; both kept in the first pick's
  own coordinates; a length's dimension line outside its bodies' extent
  as when left out (the view's upper side when both sides are as clear;
  without a body 2.5 text heights off on the view's upper side), stacked
  outside the parallel lines there — and kept as `plane` and
  `line_offset`. The other places are left to the defaults, in text
  heights, which follow the design's text height: no size in the view's
  pixels is frozen when an annotation is added. A diameter added in a view
  takes the view's plane (its `plane`, the view's horizontal its `x`).
- **A preview.** `"preview": true` checks and places the annotation as
  it would be added (the same checks, the same refusals, the same view's
  suggestion) and returns it as the [`annotations`](#annotations-1) query
  will list it once added — its `name` (the next free one), `kind`,
  `label`, `drawing` laid out after the annotations there, its texts'
  height with it among them — with `"preview": true`, without storing
  anything: the document and the undo stack stay as they were (one that
  would be broken at once is refused with why). The Make tab's Annotate
  panels draw it, dimmed, before Add, so the preview and the annotation
  added come from the same code
  (`a_preview_is_what_add_annotation_adds_and_changes_nothing` in
  `core/model-tests/analysis/src/annotation_tests.rs`).
- A datum without a `letter` takes the [next free
  letter](#next_datum_letter) (`every datum letter is in use` when none
  is left). A hole callout needs `kind: "hole_callout"`.

### `edit_annotation`

| Command | Fields | Result |
|---|---|---|
| `edit_annotation` | `name`, or `names` of several; any of `new_name`, `kind`, `color`, `group`, `visible`, `shows`, `a`, `b`, `plane`, `line_offset`, `text_offset`, `format` (only the format's fields given change), `tolerance`, `text`, `at`, `letter`, `frame` (whole), `on` (`null`: a leader again); `null` sets a field back to its default | `changed`; one undo step `Edit Distance1` / `Edit 3 annotations`, none when nothing changes |

Several are edited without a new name or picks. A datum's new letter
renames a datum still named by its letter (`DatumA` to `DatumD`) and
reaches every frame that refers to the old one, the model's and every
drawing's, in the same undo step ([Datums and feature control
frames](#datums-and-feature-control-frames)). A dimension renamed takes
the frames standing under it along (their `on`, the same undo step). The
light bulb (`visible`) is the annotation's own: the root's Annotations
folder ([The eyes of a component's
folders](app-and-agents.md#the-eyes-of-a-components-folders))
hides them all without changing it.

### `delete_annotation`

| Command | Fields | Result |
|---|---|---|
| `delete_annotation` | `name`, or `names` of several | one undo step `Delete Distance1` / `Delete 3 annotations` |

A frame standing under a deleted dimension becomes a leader to its own
pick again (no `on`), in the same step.

### `annotations`

| Query | Fields | Result |
|---|---|---|
| `annotations` | `measure_hidden` (false: hidden ones are listed unmeasured) | the annotations in the order added, each in its file form with what it measures and how it is drawn (below) |

The `annotations` query lists them as the [`measurements`
query](construction-measure.md#measurement-objects) does (the file form;
`values`, `value`, `points` … of a dimension, or `error`; a hidden one
unmeasured unless `measure_hidden`), and, where the annotation is not
broken:

- `label`: a dimension's value in words — `main` (the own text before, the
  prefix, the value in the document's length unit — written after the
  value unless millimetres — or degrees, a symmetric tolerance `±0.1` or a
  fit code), `upper` and `lower` stacked after it (deviations `+0.2`
  `-0.1`, a zero as `0`; limits; a fit's deviations with `brackets`; a
  tolerance with the decimals it needs, up to four, both of a stack with
  the same, not the value's), `after`, `tolerance` (the tolerance alone in
  words), `warning`, and `text`, all on one line (`Ø20 H7 (+0.021/0)
  THRU`, `10.1/9.9`); a note's `lines` and `text` (`Deburr / all edges`,
  also when broken); a datum's and a frame's as [Datums and feature
  control frames](#datums-and-feature-control-frames) give them; a hole
  callout's as [Hole callouts and the reference
  look](#hole-callouts-and-the-reference-look) give them;
- `disagrees: true` (only when so): its own text in place of the value is a
  number that the geometry does not measure, as a dimension of a STEP file
  can bring ([Annotations in STEP AP242
  files](import-export.md#annotations-in-step-ap242-files)); `label`'s
  `warning` says both, `the text gives 20.25, the geometry measures 20`;
- `deviations`: `{"upper", "lower"}` of its tolerance (mm or degrees);
- `drawing`, in the design's coordinates: `plane` (`origin`; `x` and `y`,
  the unit axes `text_offset` is along — a length's dimension line and
  across it, the tangent at an angle's arc's middle and its radius there,
  a circle's `across` of its axis and square to it, a note's text and up —
  and `normal`; a right-handed frame), `line_offset` and `text_offset` (the
  ones in use: dragging adds to them), `extension_lines` (from a measured
  point to the dimension line: the application leaves a gap at the point
  and runs past the line), `dimension_lines` (a length's line, run on
  under text moved past an end; a radius from the centre or a diameter
  across, run on to text outside the circle; a note's leader from its
  text to its point, then its landing), `arcs` (`center`, `radius`,
  `from`, `to` unit rays, `normal`), `arrows` (`tip` and the unit
  `direction` it points along: outwards at a length's ends and on a rim,
  along an angle's arc, at a note's point), `center` (a circle's, for its
  centre mark), `text` (`at`: its middle on the line, or a note's start;
  `direction` and `up`, unit vectors in the plane), `text_height` (mm, the
  design's), and a leader's `align`, `terminator` and `under_lines`
  ([Hole callouts and the reference look](#hole-callouts-and-the-reference-look)).
  A length's extension line starts at its measured point, or at its
  bodies' outline on the line's side where its pick is a plane; a length
  with such a pick also has `line_reach`, how it goes on when its line is
  dragged ([A length's line dragged](#a-lengths-line-dragged)). The
  application keeps the text readable within its plane (ISO 129-1), sets
  it `text_height` high in the plane (at least 9 pixels on screen) and
  sizes arrowheads by it;
- `features`: the features its picks name, as `["F2", "F4"]` (always
  there; empty for one on the origin's planes and axes alone): those of
  its picks, of its plane's pick and, for a frame under a dimension, of
  that dimension's picks (`Document::annotation_features`; the same set
  that decides `rolled_back`). Rolled back ones keep it;
- `geometry_hidden: true` (only when so): a body its picks are on is not
  shown in the model view (`Document::annotation_geometry_shown` over
  `Document::shown_bodies`): its light bulb, an occurrence's on its path
  or its component's Bodies folder hides it, or Isolate leaves it out (the
  `instances` query's `visible` and the document's isolation, as the view
  draws the bodies; a machined occurrence's piece counts as the body it
  stands for). Every body must be shown, each at its pick's `occurrence`
  (at any placement when the pick names none): a dimension across two
  bodies needs both, a note on one placement of a component follows that
  placement. A frame under a dimension follows that dimension's picks
  (its own pick is only an anchor). A pick without a body (an origin
  plane, a construction feature's datum) needs nothing. The annotation's
  own `visible` is independent of it.

```json
{"query": "annotations"}
→ [{"name": "Note1", "kind": "note", "visible": true, "features": ["F2"], …},
   {"name": "Note2", "kind": "note", "visible": true, "features": ["F4"],
    "geometry_hidden": true, …}]
```

The application draws in the model view only the entries without
`geometry_hidden` and, while a feature's edit is open, those whose
`features` hold the edited feature (as they were listed when the edit
began, since the edit rolls them back) and those with no feature
(app/COMMANDS.md, "Annotations scoped to the shown bodies and the edited
feature"). Drawings bring the model's annotations in by their own light
bulbs (a view's `model_annotations`, [The model's items in drawing
views](drawing-views.md#the-models-items-in-drawing-views)).

Code: `core/model/src/document/annotations.rs` (`annotation_features`,
`shown_bodies`, `ShownBodies`, `annotation_geometry_shown`),
`core/model-api/src/annotations.rs` (`laid_out`). Tests:
`core/model-tests/analysis/src/annotation_scope_tests.rs` (a dimension across two bodies with a
frame under it and an annotation on the origin's planes; notes on two
placements of one component, an occurrence hidden and isolated; an
edit's roll-back keeping the notes' features).

### ISO 286 fit codes

A `fit` tolerance's code (`iso286.rs`): nominal sizes over 0 up to 500 mm
(a range's bound taken up to 1e-6 mm over, the baseline tolerance),
grades IT5 to IT11, the holes C, D, E, F, G, H, JS, K, M, N, P, R, S and
the shafts c, d, e, f, g, h, js, k, m, n, p, r, s (ISO 286-1's
fundamental deviations with the Δ of K, M, N up to IT8 and P, R, S up to
IT7, M6's −9 µm of 250 to 315 mm; JS and js of grades 7 to 11 rounded
down to even micrometres when the tolerance is odd, of the finer grades
exactly half, to half a micrometre). A size over 500 mm keeps the code
and says why in the label's `warning`. Tests: `iso286::tests` (ISO
286-2's classes at 20 mm, range bounds, intermediate ranges, Δ, K8, JS
rounding and half micrometres, a size a hair over a bound, codes refused).

### Datums and feature control frames

Two kinds of annotation on one pick, drawn on a leader in their plane as
a note is (the same `plane`, `text_offset`, `at` and view suggestions; no
value, format or tolerance of a dimension's).

- **`datum`**, a datum label (ISO 5459) on a planar face, an edge, a
  round face (its axis) or a datum plane or axis: its `letter`, one or two
  capitals but I, O and Q, each letter once in the design and its
  drawings; left out, the first free one (A, B, C, … Z, then AA, AB, …).
  Its default name is `Datum<letter>` (`DatumA`). Its leader ends on the
  feature in a filled triangle (its `terminator` is `datum`). The label is
  `{"text": "A", "datum": "A"}`.
- **`frame`**, a feature control frame (ISO 1101), default name
  `Frame<n>`: `frame` is `{"characteristic", "value", "diameter",
  "modifier", "datums"}` — the characteristic (`straightness`,
  `flatness`, `circularity`, `cylindricity`, `line_profile`,
  `surface_profile`, `parallelism`, `perpendicularity`, `angularity`,
  `position`, `concentricity`, `symmetry`, `circular_runout`,
  `total_runout`), the zone's width in mm (more than 0), `diameter: true`
  for a cylindrical zone (Ø; straightness, the orientations, position and
  concentricity only), a material condition `"M"` or `"L"` (Ⓜ, Ⓛ;
  straightness, the orientations, position, concentricity and symmetry
  only) and up to three datum letters in order of precedence, each once:
  none for a form tolerance (straightness, flatness, circularity,
  cylindricity), at least one for an orientation, concentricity,
  symmetry and runout, either way for the profiles and position. Its
  leader ends in an arrow on its pick.
- **A frame under a dimension.** With `on` (a dimension's or a hole
  callout's name) a frame has no leader and stands under that
  dimension's text: its drawing is that text's place and frame with
  `"attached": "<name>"` (the application sets the frame just under the
  dimension line), it is not drawn (no `drawing`) while that dimension is
  hidden, it follows the dimension's new name when the dimension is
  renamed (the same undo step), and it becomes a leader to its own pick
  again (no `on`) when the dimension is deleted (the same step), as it
  does when a file or the document names no dimension of that name in
  `on`. Under a dimension its drawing and errors are that dimension's
  alone; its own pick (the dimension's first when it was put there) is
  only an anchor and is not checked, so it may be a vertex, a datum point
  or a whole body. A frame under a dimension whose pick is a vertex, a
  datum point or a whole body goes onto a leader with another pick in the
  same edit (`"on": null, "a": …, "at": …`): the check takes the new
  pick. `on` naming a note, a datum, a frame (itself too) or nothing is
  refused (`DatumA is no dimension`, `there is no dimension Width to
  stand under`).
- The frame's label is `{"text": "⟂ | Ø0.05 Ⓜ | A | B", "frame": ["⟂",
  "Ø0.05 Ⓜ", "A", "B"], "tolerance": "Ø0.05 Ⓜ"}` — the cells of the
  frame: the ISO 1101 symbol (⏤ ⏥ ○ ⌭ ⌒ ⌓ ∥ ⟂ ∠ ⌖ ◎ ⌯ ↗ ⌰), the tolerance
  in the document's unit (none written), each datum — with a `warning`
  (`no datum label C`) for a letter that no datum label of the model or of
  any drawing has.

`add_annotation` makes a datum of a `letter` (or `kind: "datum"`), a
frame of a `frame`; `edit_annotation` changes `letter`, `frame` (whole)
and `on`. Frames referring to a datum whose letter changes refer to the
new letter, the model's and every drawing's (the same step; refused when
a frame would then refer to a letter twice: `Frame1: datum C is referred
to twice`); the letters a frame refers to and its `on` are stored
trimmed. A datum or a frame on a leader stands on a face, an edge, an
axis or a plane: a vertex or a datum point is refused (`a datum label
stands on a face, an edge, an axis or a plane, not on a point`), and one
left on a point by a deleted dimension is broken with the reason. A
frame's datum is one label's letter: common datums (`A-B`, one datum from
two features) are not supported. A letter in use is refused: `datum A
exists` (a model datum's), `datum A exists: a datum label of Drawing1` (a
drawing's). The model's and the drawings' datum labels share one set of
letters ([Annotations on drawing views](#annotations-on-drawing-views)).

Tests: `annotation_tests` (datums and feature control frames: letters,
ISO 1101's rules, a frame under a dimension, edited, saved and read back,
the characteristics' list, a frame following its renamed dimension and
not drawn under a hidden one, `on` refused for a leader, itself and
nothing and `null` for a leader, datum names and frames' datums following
their letters, letters past Z, points refused, a frame under a dimension
from a point, frames of a deleted dimension on leaders again, the next
datum letter (not one a frame refers to), a new letter refused when a
frame would refer to it twice, a saved state opened again, a frame under a
dimension from a body, a frame's zone in inches).

### `next_datum_letter`

| Query | Fields | Result |
|---|---|---|
| `next_datum_letter` | none | `{"letter": "C"}`: the letter a new datum label takes when none is given; refused with `every datum letter is in use` when none is left |

The letter is neither a label's (the model's or any drawing's) nor one a
frame refers to, for an application to offer.

### `geometric_characteristics`

| Query | Fields | Result |
|---|---|---|
| `geometric_characteristics` | none | the characteristics in the order of [Datums and feature control frames](#datums-and-feature-control-frames), each with its rules, for an editor of frames |

Each is `{"key": "position", "symbol": "⌖", "datums": "optional",
"diameter": true, "modifier": true}`: `datums` `none`, `optional` or
`required`; `diameter` whether it may have a cylindrical zone; `modifier`
whether it takes Ⓜ or Ⓛ.

## Hole callouts and the reference look

Hole callouts on the model, and what the [annotations](#annotations) give
the application for the look of a technical drawing's dimensions
(`core/model-api/src/hole_callouts.rs`, `core/model-api/src/annotations.rs`,
`core/model-drawing/src/compose.rs`).

**Hole callouts.** An annotation of the `kind` `hole_callout` points at a
hole: its `a` is a body's round face or edge (a hole's wall, its
counterbore's or countersink's face, or a rim between them), with `at`,
where the hole was clicked. It is a leader as a note is (no value, format,
tolerance or text of its own; `name` `HoleCallout1`, …), stored and
listed as the other annotations, edited and deleted by the same commands.
`add_annotation` needs `kind: "hole_callout"`; it is refused for a pick
that is no face or edge (`a hole callout points at a hole: its round face
or edge`) and for a face that gives no hole or circle. Its `label` is
`{"text": "4x Ø6.6 THRU / ⌴ Ø11 ↧ 6.8", "lines": ["4x Ø6.6 THRU", "⌴ Ø11 ↧
6.8"]}`, worked out whenever the annotations are asked for, so it follows
the hole's size, depth and thread:

- A hole of a hole feature (its face named `F5:hole2.wall`,
  `F5:hole2.cbore_wall`, … or named after one): the callout engine of
  drawings (`mitcad_model_drawing::compose::hole_callout`, there in words,
  here in ISO 129-1's symbols) — the count of the feature's holes (`4x`,
  none for one; with the copies of them, below), the thread of a tapped hole (`M6x1 - 6H`, a size of a
  standard without classes alone, `Rp 1/2`, `1/2-14 NPT`; `LH` for a
  left-handed one, a custom thread's size and starts, `10x1.5 2 STARTS`)
  or `Ø` and the drill's diameter (a tapped hole's bore, its thread's
  minor diameter), with the hole's `diameter_tolerance` when it has one
  (`Ø6.6 H7`; not on a copy of another diameter), then `THRU` or `↧` and
  the depth (a hole to an object: its wall's length); a thread along part of the wall has its depth on the
  first line and the drill's size and depth on the second; then the
  counterbore (`⌴ Ø11 ↧ 6.8`; a counterdrill's too) or the countersink
  (`⌵ Ø12 × 90°`). Lengths in the document's unit as the drawings write
  them (two decimals in millimetres at most).
- The count with copies: where a pattern, a mirror or a
  copying move made copies of the feature's holes, every hole of the
  feature on the pick's body, its own and the copies, copies of copies too
  (`F6:inst1(F4:inst2(F3:hole0.wall))`), each once whatever pieces its
  faces are in. Only what the body has counts: a copy left out of the
  pattern, or cut away since, does not. Neither does a copy of another
  size than the hole picked (a Size per Step, a stepped parameter, a
  table's row): not its diameter only, its depth, counterbore,
  countersink and thread too. Copies
  on other bodies are those bodies'. Without copies the count is the
  feature's points.
- A copy of another size than the hole writes its own sizes, as the
  pattern built it (`Document::copied_hole`,
  `core/model/src/document/copied_holes.rs`): a Size per Step's copy its
  diameters times its factor (`Ø7.2 THRU` for the first copy of an 8 mm
  hole at 90 %; a counterbore's, countersink's and counterdrill's too),
  its depths the hole's; a tapped hole's copy the thread size it takes in
  its series, as the `threads` query lists it. A copy built with [stepped
  parameters](solid-features.md#pattern-increments-boundary-and-overrides)
  has their values at that copy. One that a `scale` about the centre of
  mass, a mirror of a scaled copy or a pattern of the body scales whole has
  its depths scaled too, and so has a hole in a body scaled after it, its
  thread at the size it has there ([The thread of a body scaled after
  it](core.md#the-thread-of-a-body-scaled-after-it)). A hole to an object has the length of the copy's
  own wall. A copy of a [table_pattern](solid-features.md#table_pattern) has
  the values its row sets.
- A round face of a thread feature: its thread (`M10x1.5 - 6g`) and `↧`
  its length when it has one.
- The wall of a hole in a sheet that a later sheet feature built again has
  the same callout, threaded or tapped, by either of its names: the cut's
  own (`F5:side(c1)`) or the sheet's (`F3:sheet_side0(F5:sheet_curve(0))`).
  Every annotation and measurement picked by the one is measured by the other.
- A face of a shaft spline (or an edge between it and another face):
  its designation, `EXT 24z x 2.5m x 30P x f ISO 4156` ([Shaft
  splines](holes-machine-elements.md#shaft-splines)).
- A face of a shaft groove (or an edge of one): its designation
  (`DIN 471 - 25`, `DIN 6885-1 - 8 × 7 × 32`), and on the second line its
  width and its bottom's diameter or its depth with their tolerances
  (`1.3 H13 × Ø23.9 h12`, `8 N9 ↧ 4 +0.2/0`; [Shaft
  grooves](holes-machine-elements.md#shaft-grooves)).
- Any other round face or edge: its diameter (`Ø20`).

Its `drawing` is a note's: the leader from the text to the arrow on the
hole's edge, at the end of the round face picked towards the side its
plane faces (the view's when added), at the point of the rim nearest
`at`. A broken pick or a hole feature that does not build breaks it with
the reason, as other annotations. A feature control frame can stand under
it (`on`, as under a dimension: its position frame on the same leader).

**What the drawing gives the look.** Each leader's `drawing` has `align`,
`start` or `end`: its text starts at the leader's end, or ends there when
it lies on the arrow's side along the text; a frame under a hole callout
has the callout's `align` and `under_lines` (the callout's lines it stands
below). A note's and a frame's leader on a face ends in a dot
(`"terminator": "dot"`), on an edge or outline in an arrow; a datum
label's in its triangle (`"datum"`). A length's extension line from a
planar face picked starts at that face's own outline (the corners of its
box, `MeasuredPicks::outlines`), on the line's side, never at the edge of
the bodies' box in mid-air; from an edge or a vertex at its point. The
places left to the defaults are in text heights, which follow the design's
text height, and keep the annotations out of the part as a drawing does:
a length's line 6 text heights past its bodies (2.5 more for each
parallel one), on the side towards the eye of the view it was added in; a
length between two planes picked has its ends slid within both faces to
their common edge on that side and to their far edge along its plane's
normal (the plane faces the eye: away from it), so that its extension
lines run from the faces' corners to a line outside the part; a view's
ties between planes facing it alike go to the one most along its up (a
horizontal plane). A leader's text (a note's, a frame's, a callout's) goes
the shortest way out of the part in its plane on an oblique leader, never
along the text nor straight up: of the directions up and out to its own
side (45 degrees, then steeper), up and out to the other side, and down
and out (in that order of preference), the one that leaves the bodies'
extent soonest without crossing a leader or a text laid out before it in
a parallel plane, 2 text heights past the extent, after a landing of 1.5
text heights level with the text's first line (the leader's
`dimension_lines`: the leader to the point, then the landing; the other
lines hang below), and moves on up past the leaders' texts laid out
before it (their size estimated from their words) and on past the
lengths' dimension lines laid out before it as seen in its plane; without
a body four along and three across from its point. A leader's text moved
(`text_offset`) nearer its point along the text than its landing is long
takes a landing of at most half that way back, so that the leader meets
it at an obtuse bend, and none right above its point; the application
draws the landing in proportion to its text as drawn (longer where the
text is held to its least height on screen). A datum label on a face
stands on a stem 3 text heights long square to that face (its normal in
the label's plane), its square centred past the stem's end (`"align":
"middle"`, no landing); on a planar face its triangle stands on the
face's outline where the stem leaves the face (the convex outline of the
face's box corners seen in the label's plane), its base along that
outline and the stem square to it in the plane. A round face's circle (a
radius, a diameter) is drawn at the face's end towards the default
isometric view's eye. A radius, and a diameter without a plane, lie in
the circle's plane, the text out from the bodies' middle, one and a half
radii and at least three text heights past its rim, a diameter on a
leader from outside with its one arrow on the rim and no centre mark. A
diameter added in a view takes the view's plane as a note does: there it
is a leader from outside to the rim's point that lies out from the
bodies' middle, its arrow on the rim, its text level on a landing
(`align` as a note's), laid out as a note's; a frame under it stands
below its text as under a hole callout; an angle's arc is five text
heights out without its picks' reach. The automatic text height takes
the size of the design (its root's bodies with the annotated ones).

Tests: `api::hole_callouts::tests` (a hole found in its faces' names and
told from its copies, a body's holes counted once each),
`core/model-tests/features-patterns/src/copied_hole_callouts_6723_tests.rs`
and with the real kernel `tools/cli/drawing-scaled-copy-callout-test.py`
(copies of another size write their own),
`core/model-tests/features-patterns/src/copied_hole_rows_6730_tests.rs` and
`tools/cli/drawing-table-row-callout-test.py` (a table's rows, threads of
copies scaled whole),
`api::annotations::tests`
(`extension_lines_start_at_the_picked_geometry_not_at_a_box`,
`a_datum_stands_on_its_faces_outline_and_a_diameter_on_a_leader`, the
defaults in text heights), `compose::tests`
(`hole_callouts_in_words_and_in_symbols`), `document::annotations::tests`
(the kind), `core/model-tests/analysis/src/annotation_tests.rs`
(`hole_callouts_write_their_holes_from_the_feature`: a simple, a through
counterbored, a countersunk, a tapped, a partly tapped and a custom-thread
hole, the drill's size changed; `a_hole_callout_takes_a_frame_and_breaks_with_its_hole`).

## Annotations' height, colour and placement

The [annotations](#annotations) of the model drawn as a technical
drawing's dimensions (ISO 129-1, ISO 3098, ISO 1101;
`core/model/src/document/annotations.rs`, `core/model-api/src/annotations.rs`,
`api/analysis.rs`).

**Text height.** The annotations' texts are one height in model units
(mm), in their planes, so that they grow and shrink with the model like
their lines: the design's setting
([`set_annotation_text_height`](#set_annotation_text_height)), or, left
unset, the automatic one — of the ISO 3098 series 2.5, 3.5, 5, 7 and 10 mm
the largest at most a fiftieth of the size of what is annotated (the
diagonal of the box of the bodies the shown annotations' picks are on),
at least 2.5 mm; 3.5 mm when no body is known (datums only). Each
annotation's `drawing` has it as `text_height`. The application keeps a
text at least about 9 pixels high on screen when zoomed out.

**Auto colour.** A new annotation's `color` is `auto` when none is given
(`add_annotation`, `add_measurement`): no colour of its own, the neutral
annotation colour the application draws it in, which follows the view's
background tone (near-black on a light background, light grey on a dark
one). `color` takes `auto` in any case as it takes `#rrggbb`. An
annotation stored in a design file with one of the program's former
default colours (`#d9480f`, `#1971c2`, `#2f9e44`, `#c2255c`, `#7048e8`,
`#e67700`) is read as `auto` (and saved so). A colour given in a command,
or any other stored one, stays the annotation's own.

**Placement of a length.** Left out (`line_offset` not set: added
without a view, or set back to the default with `null`, the editor's
Automatic), a length's dimension line lies outside its bodies' extent in
its plane: of the corners of the boxes of the bodies its picks are on,
projected across the ends in the plane, on the side they reach less far
past the ends (`y`'s when as far; when added in a view, the side towards
the view's eye), 6 text heights past the farthest corner there; a
parallel line laid out before it (by the order of the annotations, a
shown length in a parallel plane, along the same direction, overlapping
it along the length) that it would come within 2.5 text heights of moves
it 2.5 text heights past that line, on its side. A line set (by a view
when added, or dragged) keeps its place. The places are worked out from
what `measure_picks` keeps for the picks (`MeasuredPicks::extent`,
`MeasuredPicks::faces`: the bodies' boxes placed by their occurrences, the
planar faces at the picks), measured again only when the picks' bodies
change.

Tests: `api::annotations::tests` (a length outside a box's extent and a
second one stacked outside it, one elsewhere along it not, one set by hand
kept; an offset of planes leaving the box at its outline; a view's plane
of the part), `document::annotations::tests` (old default colours read
as Auto, the ISO 3098 series by size, heights refused),
`core/model-tests/analysis/src/annotation_tests.rs`
(`lengths_are_placed_outside_the_body_and_stack_outside_each_other`,
`the_text_height_is_automatic_or_set_for_the_design`).

### `set_annotation_text_height`

| Command | Fields | Result |
|---|---|---|
| `set_annotation_text_height` | `text_height`: mm, 0.1 to 1000, or `null` for the automatic one | undo step `Annotation Text Height` (nothing to recompute), none when nothing changes; out of range refused (`an annotation text height is 0.1 to 1000 mm, got 0`) |

The design file keeps a height set as `annotation_text_height`.

### `annotation_text_height`

| Query | Fields | Result |
|---|---|---|
| `annotation_text_height` | none | `{"text_height"` (the one set, `null` for the automatic one)`, "in_use"` (mm), `"automatic"` (the one the size gives), `"series": [2.5, 3.5, 5.0, 7.0, 10.0]}` |

## Annotations on drawing views

Dimensions, centre marks and centrelines, leader notes, datum labels,
feature control frames, surface finish, weld and edge break symbols, hole
callouts, tables and balloons on a drawing's views, lines, arcs, texts and
hatches drawn in them, and text notes, symbols, lines and texts on its
sheets (`core/model/src/drawing/annotate_def.rs`,
`core/model-drawing/src/annotate.rs`, `api/drawing_annotations.rs`). One
engine with the [annotations of the model](#annotations): a dimension's
value is written by the same code, with its prefix (Ø, R), decimals, own
text (`format`: `decimals`, `prefix`, `before`, `after`, `replace`, and
the length display), tolerance (`tolerance`: `symmetric`, `deviations`,
`limits` or an ISO 286 `fit` code) and the same checks; a datum label's
letter and a frame's `frame` are those of [Datums and feature control
frames](#datums-and-feature-control-frames). The commands are
[`add_drawing_annotation`](#add_drawing_annotation),
[`edit_drawing_annotation`](#edit_drawing_annotation) and
[`delete_drawing_annotation`](#delete_drawing_annotation); the queries
[`drawing_pick`](#drawing_pick) (what a click picks),
[`drawing_snap`](#drawing_snap) (where a placing click or a drag lands)
and [`drawing`](#drawing) (the sheet as drawn).

| `type` | Picks | Shows |
|---|---|---|
| `dimension` | one or two | the dimension its picks choose, stored as that type ([Dimensions chosen by their picks](#dimensions-chosen-by-their-picks)) |
| `linear` | two | the distance of the picks along the view's x (`"along": "horizontal"`), its y (`"vertical"`) or `"aligned"` (square to a straight edge picked, else along the line between them), or along or square to a reference edge (`"parallel_to_edge"`, `"perpendicular_to_edge"` with `reference`: [Linear dimensions aligned to an edge](#linear-dimensions-aligned-to-an-edge)); left out, from the placing click ([Linear and ordinate dimensions](#linear-and-ordinate-dimensions)); a straight edge stands for its middle, its extension line starts at its end nearer the dimension line |
| `angle` | two straight edges, circles or arcs seen edge on, free-form edges drawn as straight lines, centre lines, edge extensions' lines or straight lines drawn in the view | the angle of one sector of their crossing as seen, an arc about their corner (refused for parallel ones) with an arrow at each end, each along the chord from its tip to the arc's point an arrow length back so that its base's middle lies on the arc; the value outside the arc's middle, across its bisector, its near edge 1 mm clear of the arc whatever the text's height ([Angles](#angles)) |
| `radius`, `diameter` | a circle or a round face, or a centre pattern's circle | its true radius or diameter: end on, a line from the centre (across for a diameter) to the rim, run on to the text on a shoulder; from the side, a linear dimension across it ([Radii and diameters](#radii-and-diameters)) |
| `ordinate` | an origin and a point | the point's coordinate from the origin along the view's x or y (`along`), on a leader to the origin's level |
| `center_mark` | a circle seen end on, or a round face from the side | crossed centre lines beyond the rim, or the face's centreline ([Centre marks, centrelines and extensions](#centre-marks-centrelines-and-extensions)) |
| `centerline` | a round face, two circles or points, two parallel edges, or two concentric arcs | the axis; the line through the centres; the line halfway between the edges, over both; a curved slot's centre arc. A circle seen edge on counts as the straight line it is drawn as: two of them, or one beside a straight edge or a section's cut line, whose lines are parallel and not one line give the line halfway between those lines, over both (a turned part's end faces' rims: square to its axis, as long as the larger rim); two drawn on one line keep the line through their centres. A circle seen tilted (drawn as an ellipse, as on an isometric view or on an inclined face) is no such line: it counts by its centre, so two of them give the line through their centres |
| `center_pattern` | one circle seen end on, or several | the pattern's circles found from one, with the circle or the line through their centres |
| `edge_extension` | two straight edges, or one | thin lines running the edges on to where they meet, or one edge beyond its ends |
| `note` | one | `text` (lines split at `\n`) on a shoulder, a leader to the pick's point nearest where it was clicked ([Leaders and symbols](#leaders-and-symbols)) |
| `datum` | one | the letter (`letter`; the first one neither the drawing's datum labels nor the model's have) in a square on a leader ending in a filled triangle (ISO 5459; a filled dot on a face picked face on, `terminator`): the triangle's base along the pick at the tip (an edge's direction, a circle's tangent, a round face's outline; square to the leader on a point), on the square's side of it; the leader from the triangle's apex to the middle of the square's side that faces it (bottom, top, left or right), never through the square or its letter |
| `frame` | one | `frame`'s cells (the characteristic's symbol drawn as lines, the zone, the datums) on a leader from the end of the frame its arrow lies beyond, else from the middle of its lower or upper side, never through the frame |
| `finish` | one; none on the sheet | ISO 1302's symbol on the surface: `finish` `{"process": "any" \| "removal" \| "no_removal", "text": "Ra 1.6", "rotation": 30, "stand": "left"}`, square to its pick on the side away from the material unless turned by `rotation`; without `view`, with `sheet` and `at`, a symbol of the sheet |
| `hole_callout` | a hole's circle seen end on, or its round face from the side | the lines the model's hole callout writes for that hole, on a shoulder with a leader to the pick ([Hole callouts on drawing views](#hole-callouts-on-drawing-views)) |
| `weld` | one: an edge, a corner or a joint's edge | a weld symbol by ISO 2553 or AWS A2.4 as the drawing's standard says ([Weld symbols on drawing views](#weld-symbols-on-drawing-views)) |
| `edge_break` | one: an edge or a corner | an edge break symbol by ISO 13715 ([Edge break symbols on drawing views](#edge-break-symbols-on-drawing-views)) |
| `hole_table`, `parts_list`, `bend_table` | none, or a hole table's origin | a table ([Tables on drawing views](#tables-on-drawing-views)) |
| `balloon` | one: an edge or a face of a component's body | that component's number in a parts list, in a circle on a leader to the pick |
| `line`, `arc`, `rectangle`, `hatch`, `text` | none (`refs` for a drawn item's points) | lines, arcs, rectangles, hatches and texts drawn outside the model, in a view or on the sheet ([Lines, arcs, texts, rectangles and hatches](#lines-arcs-texts-rectangles-and-hatches)); a `text` on the sheet is a text note |

**Places** are kept in millimetres of paper, relative to the picks, so
an annotation keeps its look at any scale and moves with its view and the
model: `line_offset` (a linear dimension's line across from the middle
of its picks, an ordinate's level from its origin, an angle's arc radius,
at least 2 mm whether dragged, placed or given; when left out, a linear
dimension's line goes 10 mm beyond the view's box on the side of its
picks), `text_offset` (along and across a dimension line; a leader's
text, a datum's square, a frame, a symbol from the arrow's point: 10, 8
by default, a datum's square's lower middle 0, 12, a balloon's circle 12,
10, a weld symbol's reference line 12, 10; a circle's text and a hole
callout's on a circle seen end on from its centre), `at` (where a
leader's pick was clicked, in view millimetres), `tip_along` (where a
leader's tip sits along its pick: [Leaders and symbols](#leaders-and-symbols)).
The commands place exactly where they are told; the application asks
[`drawing_snap`](#drawing_snap) where a click or a drag lands.

**Following the model.** Whenever the sheet is drawn each pick is found
again by its name (`Kernel::edge_geometry`, `Kernel::face_geometry`), so
the annotation follows the model; one that is gone (its body no longer
shown by the view, its edge or face not in the body, a face that is not
round) makes the annotation **broken**: it is not drawn or exported, the
`drawing` query says why and gives it a small box beside its view, and
the sheet's warnings say `annotation 2 on view 3: the face F4:side(c1) of
Body1 is gone`. Paths and names of picks follow the design: an
occurrence moved to another parent takes the picks' paths along, a
component's copy maps its drawings' picks (bodies, occurrences, the
features in edge and face names), and a component's drawing refuses a
move of an occurrence out of it. A view's deletion takes its annotations
along. A view turned in its own plane (`edit_drawing_view`'s `rotation`)
turns its annotations with it (where a leader was clicked, a leader's or
a circle's text from its point; a horizontal or vertical dimension keeps
measuring along the same direction of the model: a quarter turn makes a
horizontal one vertical or the other way, another angle keeps its
`turn`, degrees, in the file; setting a dimension's `along` drops its
`turn`); a view that looks another way keeps its annotations on their
picks, broken where the view no longer sees them ([Drawing defaults,
sketches, patterns and turned
views](drawing-views.md#drawing-settings)).

**Pictorial views** (an isometric view, a projected view from a corner,
any view that does not look along an axis of its component, and their
details): lengths along the view's x or y, ordinates and angles would be
foreshortened, so a horizontal or vertical linear dimension, an ordinate
and an angle are refused there (`the view looks at the model from an
angle: …`; drawn broken when a file has one); a linear dimension is
aligned there unless told otherwise and measures the true distance of its
picks' points in 3D (a straight edge's middle, a circle's centre, a
crossing on its first edge); radii and diameters are true anyway; a
baseline and a chain series take their picks as points too. A base view
along a given direction (not a standard one) that looks square at a
planar face of a body it shows, and its details, are orthographic for the
annotations whose picks all lie on such bodies; the isometric presets and
the corner views stay pictorial whatever face they look square at. An
aligned dimension on any view along no axis measures its picks' true
distance in 3D (in the face's plane the same as the projected one). Every
other annotation on a pictorial view keeps the pick the view shows: a
note's and a balloon's arrow, a datum label's triangle, a frame's, a
surface finish symbol's and a weld symbol's tip stay on the edge, where
they are placed, laid out and edited with `at`, `shift`, `picks`, `slide`
or `reach`.

**Datum letters** are one set for the model and its drawings: a datum
label of a drawing takes the first letter that neither the model's nor
any drawing's datum labels have and no frame refers to (the model's
[`next_datum_letter`](#next_datum_letter), which counts the drawings'
too), and a letter in use anywhere is refused (`datum A exists: DatumA`,
`datum B exists: a datum label of Drawing1`), in the model as on a
drawing. An edit that keeps an annotation's letter is no new claim (a file
where two drawings share a letter edits as it is). A copy of a component
(Paste New, Insert Component as a copy) gives its drawings' datum labels
the next free letters where theirs are in use in the design, and their
frames refer to the new letters. A datum's new letter reaches every frame
that refers to its old one, in the same undo step: a model datum's
(`edit_annotation` with `letter`) the model's frames and every
drawing's, a drawing datum's (`edit_drawing_annotation` with `letter`)
its own drawing's frames, the other drawings' and the model's. A frame,
of the model or of a drawing, warns of a datum no label has only when
neither the model nor any drawing has that label.

**What views add.** A view's own centre marks and centrelines
(`center_marks`), the dimensions of its sketches (`retrieved_dimensions`)
and the model's annotations it brings in (`model_annotations`) are view
settings ([Drawings in the design](drawing-views.md#drawings-in-the-design),
[The model's items in drawing
views](drawing-views.md#the-models-items-in-drawing-views)); a
pick may name the lines they draw ([Picks of drawn
lines](#picks-of-drawn-lines)). A hidden view draws none of its
annotations, whatever their own `hidden`.

**Files**: a view's `annotations` (`id`, `type`, `picks`, `along`,
`line_offset`, `text_offset`, `at`, `tip_along`, `format`, `tolerance`,
`text`, `letter`, `frame`, `finish`, `weld`, `edge_break`, `table`,
`height`, `color`, `arrows`, `reach`, `pattern`, `reverse_a`,
`reverse_b`, `terminator`, `text_from_center`, `turn`, `reference`,
`pitch_circle`, `angular_spacing`, `inspection_outline`, `hidden`), its
`sketch` (lines, arcs, texts and hatches drawn in it); a sheet's `notes`
(`id`, `text`, `at`, `height`; a sheet's surface finish symbol `finish`
and no `text`) and `sketch`; each left out when empty, off or at its
default. Ids are unique among a drawing's annotations and notes; a
drawing's datum letters too. A file with a field this version does not
know is refused (`deny_unknown_fields`).

Classes: the commands and the queries are the model's. Tests: the tests
in `core/model-drawing/src/annotate.rs` (measures, layouts, checks,
symbols), `core/model-tests/drawing-views/src/drawing_annotation_tests.rs`
(dimensions by names and by clicks with tolerances and fit codes, the
model changed under them, drags, broken ones, a diameter end on and from
the side, centre marks automatic and on request, an ordinate, notes, datum
labels, frames, finish symbols, text notes, a baseline, the file, the
export, refusals), `core/model-tests/drawing-views/src/pick_tests.rs` (a
section's picks behind its plane and of the faces it cuts, picks across
breaks and into details, edges on one another told apart by the eye, arcs
and whole circles, a pictorial view's refusals and aligned dimension in
3D, an angle's radius kept, a round face's own ends and a half hole's
centre mark, datum letters shared with the model, a component's copied
drawing's picks, retrieved dimensions of the view's own bodies once),
`core/model-tests/drawing-views/src/model_follow_tests.rs` (a new sheet
without the last one's text notes; views, dimensions and balloons
following an occurrence moved to another parent, and a component's
drawing refusing a move out of it; retrieved dimensions of a translated
component and of one placed twice; datum letters changed in the model and
on a drawing reaching every frame), `core/model-tests/drawing-views/src/drawing_annotation_tests.rs`
(`a_balloons_and_a_notes_arrow_slide_along_their_edge_on_an_isometric_view`),
`core/model-tests/drawing-views/src/feature_tests.rs` (a dimension turning
with its view), `app/tests/drawing_tools.cpp`, `tools/ui-drawings-test.sh`,
`tools/ui-windows-drawings-test.ps1`.

### Picks on drawing views

**Picks are model topology seen through the view.** A pick is
`{"body", "occurrence", "edge" | "face", "point"}`: a body the view shows,
where an occurrence places it (a path from the drawing's component; none
for its own placement), and one of its edges or round faces by its
topological name, or a point of an edge (`"start"`, `"end"`, `"center"`:
a circle's centre, a straight edge's middle; a round face's `"center"`:
its axis). Commands take a pick, or a sheet point (`[x, y]`, mm) where the
view's pick is found as a click finds it ([What a click
picks](#what-a-click-picks)). An arc is where it is (seen end on its range
of angles, from the side its reach), and a whole circle has no start or
end to pick. A round face reaches between the circles of its own edges
(not those of another face on its axis); one bounded by curves that are no
circles (a cross hole meeting a round outside or a bore) reaches between
the points of all its bounding edges (the curves sampled by
`Kernel::edge_polylines` within 0.01 mm, `BodyGeometry::round_ends`) and
turns round its axis as far as they do (all the way with a seam; else all
but the widest gap between the points' angles; its circles' turn where it
has circles): it is offered seen from the side as a hole with circular
ends is (a Diameter, Auto, a Center Mark's side view, a Centerline, the
view's automatic centreline when it turns at least half way round); seen
end on, a face that turns all the way is its circle, one that does not
and has no circle is not offered.

A pick may also be:

- **A piece of a section's cut line.** A section sees what lies behind its
  plane (an edge in front of it is no pick, one across it is cut there)
  and picks a planar face where its plane cuts it: the cut edges in the
  face's plane, joined end to end, are that face's cut line in pieces (a
  face cut beside a hole is cut in two); a click picks the piece under it,
  `{"body", "face", "on_cut": [u, v]}`, its middle in the face's own
  coordinates (as `on_face`'s below), found again on every draw as the
  piece that point lies on (one it lies on no piece of makes the
  annotation broken: `the point picked on the cut of the face … lies on no
  piece of it`), with its ends (`"point": "start"` or `"end"`, the piece's
  ends along the line, picked as corners where no edge's end is seen) and
  middle (`"center"`). A face picked without `on_cut` is its whole cut
  line, from its first piece's start to its last piece's end across the
  gaps; no `point` but `center` goes with it. A round face whose axis is
  parallel to the plane and nearer it than its radius is cut along two
  straight lines, each the round face's cut line in pieces, `{"body",
  "face", "on_cut": [t, angle]}` (mm along its axis from its axis point and
  the angle round the axis, radians, from the first of `face_axes(axis)`
  towards the second), with the same ends and middle (a piece's point that
  lies on no piece any more: `the point picked on the cut of the round
  face lies on no piece of it`). A torus face cut through its axis (a
  fillet round a turned part; within 0.001 mm of the axis) is cut along a
  circle of its tube's radius on each side of the axis, a sphere face along
  a circle: each piece, `{"body", "face", "on_cut": [a, b]}` (on a torus
  the angle round its axis and the tube's angle there, 0 out from the axis,
  a quarter turn along it; on a sphere its longitude and latitude about the
  body's z axis), is seen end on as an arc of that circle (a whole circle
  where nothing breaks it), with its ends and `"center"` its centre, and
  stands for the view's torus outline arc seen from the side (`side`)
  where that lies on it; a torus cut off its axis leaves curves that are
  no circles and offers no such pick; a piece has no extreme points of its
  own. Refused when lost: `the point picked on the cut of the rounded face
  lies on no piece of it`, `the section's plane no longer cuts the rounded
  face in a circle`.
- **A point on a face** (`on_face`). A Datum Label click inside a planar
  face's outline, where the view sees the face face on and no edge, point
  or round face is within reach (`drawing_pick`'s `type` `datum`, or its
  `want` `datum`; `seen` `face`), picks the face with the point:
  `{"body", "face", "on_face": [u, v]}`, the point in the face's own
  coordinates (millimetres from its plane's origin along axes chosen from
  the plane's normal, in its body's coordinates), so it keeps its place on
  the face when the model or the view changes. The face nearest the eye
  wins. `on_face` is refused with an edge or a point.
- **An extreme point** (`extreme`, a direction in its body's coordinates):
  the point of what the rest of the pick names (an edge, a round face seen
  from the side or end on, a torus face's side, an outline) that lies
  furthest that way as the view sees it: a circle's point facing that way
  (an arc's, or its end furthest that way), a line's end (its middle when
  it runs square to the direction), a round face's outline on that side.
  A linear dimension from an edge to an extreme point measures to that
  point (a vertical one from a bend's straight bottom edge to the top of
  its outline reads its overall height). `extreme` takes no `point`,
  `on_face`, `on_cut` or `drawn` (`an extreme point is of an edge, a round
  face or an outline picked whole`).
- **An outline of a curved face** (`outline`, a point of it in its body's
  coordinates): a silhouette of a curved face other than a cylinder (a
  cone, a sphere, a torus, a free-form face) seen along the view's
  direction, as the geometry kernel works it out
  (`Kernel::face_silhouettes`, kept per body version and direction). A
  torus seen from the side keeps its tube's arcs either side of its axis
  (`side`); a silhouette on an edge's line is that edge. A silhouette that
  is a line, or a circle or an arc seen end on (a torus's outer and inner
  outlines seen along its axis and a sphere's outline are their circles,
  taken from the surface), is picked whole (`drawing_pick`'s `seen`
  `line` or `circle`); alone it makes what an edge of its kind makes. A
  silhouette of another curve is picked by its extreme points only. On
  every draw the outline is found again: of the face's silhouettes seen
  along the view's direction, the one nearest that point; when the face
  has none there any more the annotation is broken: `the outline of a
  curved face it was picked on is gone: the view no longer sees the face
  turn away there`. `outline` is a pick of a curved face alone (`an
  outline is a pick of a curved face alone`; with `point` `center`: a
  circle outline's centre).
- **Where a detail's circle cuts an edge** (`"point": "detail_start"` or
  `"detail_end"`): where a straight edge, an arc or a circle first enters
  the detail's circle along it from its start, or last leaves it before
  its end, found again on every draw from the edge and the circle, so it
  follows the model and a moved or resized circle. Where that end of the
  edge has come to lie inside the circle the pick is that end, as `start`
  or `end`, and its annotation is not broken. Off a detail (`only a detail
  view's circle cuts an edge`) and on anything but an edge picked alone
  (`where a detail's circle cuts an edge is picked by the edge alone`)
  they are refused; a free-form edge has none (its pick is its chord).
  Only real cuts are offered: `drawing_pick` offers them to a click as
  edges' ends are (a point wins over an edge near it), the pick list
  names them *Detail boundary point of Body1*, and `drawing_corners`
  lists them.
- **Where two edges cross** (`crossing`): the second edge beside the
  pick's own (the first, picked whole: its `edge`, no `face`, `point`,
  `on_face`, `on_cut`, `drawn`, `side`, `outline`, `extreme` or `bend`):

  ```json
  {"body": "F25.b0", "occurrence": "O1/O13", "edge": "E{…}",
   "crossing": {"body": "F28.b0", "occurrence": "O1", "edge": "E{…}", "sense": -1}}
  ```

  `body`, `occurrence` and `edge`: the second edge, of the same body or
  another the view shows; `sense`: which way the second edge crosses the
  first there, each followed from its start as the view sees it (a circle
  or an arc counter-clockwise): `1` from the first's right to its left,
  `-1` from its left to its right, `0` where it only touches the first (a
  straight edge on a circle's tangent, two circles side by side); `index`
  (0 when left out): which of the points of that sense, in order along the
  first edge from its start. The two crossings of a straight edge and a
  circle, or of two circles, have opposite senses, so a pick names one of
  them; when the picked one is gone (the edges moved apart, one shortened
  short of it) the pick is broken (`the two edges no longer cross where it
  was picked`, `… no longer touch …`), never taken for the other. Each edge
  is taken as the view draws it: a straight edge as its line, a circle or
  an arc seen end on as itself and seen from the side as its line across,
  over the extent the view shows of it (a section's what lies behind its
  plane, a detail's what lies in its circle); lines that run along each
  other meet at no point of their own. The point is found again on every
  draw from both edges, so a dimension on it follows the model (an edge
  moved, a circle's radius changed). In the model the point stands on the
  first edge (between a straight edge's ends, so an aligned dimension on a
  pictorial view has its depth). Linear dimensions (horizontal, vertical,
  aligned; Auto, a baseline and a chain) and ordinate dimensions take it
  as a point; every other annotation refuses it (`where two edges cross is
  a point a linear or an ordinate dimension measures from`). A drawing
  copied with its component, or whose occurrences move, renames the second
  edge's body, occurrence and edge as it does the pick's own. Refused: a crossing with a point or another field of
  its first edge (`where two edges cross is picked by the two edges
  alone`), one edge twice (`… picked by two different edges`), a sense
  other than 1, -1 and 0, a circle seen at a slant (`… seen at a slant is
  drawn as an ellipse …`) and a free-form edge (`only straight edges,
  circles and arcs are measured to where they cross`).
- **A bend line of a Flat Pattern view** (`bend`, [Flat Pattern
  views](drawing-views.md#flat-pattern-views)), and a
  **point along a centre line** (`along`, for lines and arcs drawn in a
  view: [Lines, arcs, texts, rectangles and
  hatches](#lines-arcs-texts-rectangles-and-hatches)).

**Edges and faces stored as splines.** A drawing reads the edges and
faces of the bodies its views show (`DrawingAnnotationsOps::geometry_kept`)
as the `edges` and `faces` queries do ([Faces and edges with
geometry](core.md#faces-and-edges-with-geometry)): an edge stored as a
B-spline or Bezier curve within 1e-6 mm of a line or a circle is that line
or circle, and a face stored as a B-spline, Bezier, revolution or
extrusion surface within 1e-6 mm of a plane or a cylinder is that one
(`face_lists::recognise_listed_edges` and `recognise_listed_faces`). A
body folded by `sheet_fold` or a sheet feature, and the developed blank of
a Flat Pattern view, store their flanges' planes, bends' cylinders and
holes' rims so; in their views a hole's rim seen end on, or its wall,
gives its diameter, a rounded slot's end and a bend's arc seen end on
their true radius, and two straight flange edges the angle between them.
The pick follows the model edge or face by its name: the dimension is
measured on the model geometry, not on the lines the view draws, so it is
the same whether the view is drawn exactly or as fitted strokes. An edge
on no line and no circle (a free-form one) keeps its stored type and is
still picked whole, by its ends and for a linear dimension; where the view
draws it curved, its chord is no straight edge: the Angle type does not
pick it, Auto makes a linear dimension rather than an angle of it and
another edge, and an `angle` on it is refused (`an angle is between two
straight edges: a curved edge has no straight line to measure it on`).
Where the view draws it as its chord it is a straight edge
([Angles](#angles)). A circle's or an arc's edge seen edge
on is drawn as a straight line and is one for an angle ([Angles](#angles)). A fitted stroke the view draws is
never taken for a circle.

**A detail sees an edge as it draws it.** An edge picked whole on a
detail is the piece the view draws, cut to the circle by the rule the
view draws its lines with (`clip::inside_circle`,
`clip::ranges_inside_circle`): a straight edge to its chord inside the
circle, an arc to its piece inside (where the circle cuts it twice, the
piece nearest its middle), a free-form edge's chord as a straight edge's
(kept whole where the chord misses the circle). A linear or an aligned
dimension, a baseline or a chain series, an angle between lines, an
extreme point and a leader on the edge take that piece: an extension line
starts 1 mm off the end the view draws. An edge wholly inside the circle
keeps its whole length; a whole circle stays whole. An
edge with no piece inside the circle is no pick there: `the edge lies
outside the detail's circle` (an annotation on one is broken). On a
detail of a section the section's cut comes first, then the circle. A view
sees what it shows: an edge's part nearest the click must lie inside a
detail's circle and outside a break's band (a long edge across a band or
into a detail is picked where it shows).

#### What a click picks

`drawing_pick` and a command's picks given as sheet points use one
picker (`pick_at_from`, `pickable`). The candidates are the bodies' named
edges (`Kernel::edge_geometries`) and round faces
(`Kernel::face_geometries`, cylinders, their ends the body's circles on
their axis), the silhouettes and the cut lines' pieces above, projected
as the view sees them (a circle end on as a circle, from the side as its
diameter, tilted as the ellipse it is drawn as: [Circles seen
tilted](#circles-seen-tilted); a round face from the side as its axis
between its ends), and the lines the view draws ([Picks of drawn
lines](#picks-of-drawn-lines)).
A point (an edge's end, a circle's centre, an extreme point, a crossing a
dimension takes) within 2 mm of paper comes first (a circle or an arc
nearer the click may come before it: "Which comes first" below), else an
edge or a face within 3 mm, of what the type wants: an ordinate a point, a
circle's rim or a round face giving its centre; an angle a straight edge,
a circle or an arc seen edge on, a free-form edge drawn as a straight line or a centre
line the view draws; a radius, a diameter and a centre mark a circle or a
round face; a hole callout a circle or a round face. Picks as near as one
another (within 0.25 mm of paper) are told apart by the view: the one the
projection draws as a visible line first, then the one nearest the eye.

A plain click takes only what the view draws, for every `type` and
`want` but `snap`:

- **Left out**: a seam (an edge between a face and itself) and its ends,
  unless the seam lies on a visible line of the view where the click is
  nearest it and along it from there (a revolved body's outer outline, not
  a hole's seam whose end touches the rim of the hole seen tilted); an
  edge the view sees end
  on (a point) and its ends (a corner there is still the drawn edges' ends
  that meet there); a whole circle's rim point (an extreme point of a
  whole circle or round face seen end on; an arc's, a silhouette's and a
  round face's seen from the side stay, as they stand for a drawn line); a
  centre (`"point": "center"`) unless a centre mark or a centre line the
  view draws (its automatic ones, its centre mark, centre pattern and
  centreline annotations) passes within 0.05 mm of paper of it. A circle
  within reach is taken instead, and a dimension to it measures to its
  centre; `want: point` still takes a circle's centre through its circle.
- **Hidden and tangent lines**: an edge, its end or its extreme point
  that lies, where the click is nearest it, on a hidden line the view
  does not draw for its body, or on a tangent line the view does not draw
  for its body. A body's lines follow the view's own choices for that body
  or the occurrence that places it (`body_edges`,
  [Hidden and tangent edges per body in drawing views](drawing-views.md#hidden-and-tangent-edges-per-body)),
  otherwise its style's `hidden_lines` and `tangent_edges`; a view that
  draws no hidden lines (an isometric or a section view) draws none for
  any body. Where the view draws the line
  for its body (hidden lines dashed, tangent edges thin), the click takes
  it. What lies on a line the view
  draws (a visible one, a cut face's outline, a hidden line it shows) is
  always taken. To tell a hidden or a tangent line from one the view does
  not draw for another reason (a thread's convention), the view is
  projected again with every line, once per query and kept in the views'
  projection cache, from the bodies whose boxes reach the click alone; an
  edge on no line of that projection, or on a visible line of it, is
  taken. A drawing drawn only from the cache takes the edge.
- **A round face seen from the side** (`seen` `axis`) when none of its two
  outlines (its radius either side of its axis; half of four points along
  each within a tenth of its radius) lies on a line the view draws while
  one lies on a hidden or a tangent line of the view's projection with
  every line. A face on no line of that projection either is taken.
- **A straight edge on a round face's outline or axis wins.** A click for
  anything (`want` `any`, `dimension` or `datum`, Auto, a linear
  dimension, a note) that finds a round face seen from the side on its
  outline, nearer the outline than half its radius from its axis, picks
  instead the straight edge drawn along that outline within 3 mm of
  paper, parallel to the axis (the edge where a rounded tube's corner
  meets its flat side; alone it is the tube's length); a click on the axis
  (within half the radius) takes a straight edge the view draws along the
  axis (both its ends on the axis's line within 0.05 mm of paper), rather
  than the face, whichever is nearer the eye. The `radius`, `diameter`,
  centre mark types (`want` `round`, `circle`) take the face.
- **A centre line's centre.** A click on a line of a centre mark the view
  draws (its automatic centre marks while `center_marks` is on, on hidden
  circles and axes only of bodies whose hidden lines the view draws, a
  `center_mark` annotation's mark, or a `center_pattern`'s radial line
  through one of its circles), within 3 mm of paper and with no edge or
  point within reach, picks the centre of that mark's circle or arc
  (`"point": "center"` of its edge), for `want` `any`, `point` and Auto:
  `"seen": "point"`, `"center_line": true`, `items` with the mark's line
  first, then the centre. A corner and such a centre make a `linear`
  dimension, placed above or below them `horizontal`, beside them
  `vertical`. A click away from a drawn mark picks nothing there (a circle
  without a mark keeps its rim and centre picks only); a round face seen
  from the side is picked on its axis, its centreline.
- **Words in the answer**: `seam: true` for a seam or a point of one,
  `rim: true` for a whole circle's rim point, `undrawn` for what the view
  does not draw (`hidden`, `tangent`, or `left_out` where the view's own
  line choice leaves it out, `shown: false`), `feature`, the name of the
  feature that made the round face (a cylinder or a torus) the pick is of
  or bounds (`Hole1`), so that the application can name a centre and a
  point beside it differently ("Hidden edge of Plate").
- Picks already stored (an annotation's `pick` objects) resolve whether
  drawn or not; `snap` takes any point.

**Where a round ends.** A circle or an arc seen edge on and a
round face seen from the side are drawn as straight lines, whose ends are
often no vertex of the model: the top of a plate with a rounded end seen from
its side, the corners of a turned part. Each such end is a point a click
takes, for whatever takes a straight edge's end (`want` `any`, `dimension`,
`datum`, `point`, `snap` and the types that ask them):

- its pick is the edge, else the round face, with the direction the end lies
  in as `extreme`, so that it follows the model; the answer says `corner:
  true`, and the application names it as a sharp corner (*Corner of Base1*).
  An end that is the arc's own start or end stays that; where the lines of an
  edge and of a face end in one place, the edge's is the pick; where another
  point a click takes lies there, that point;
- a round face has an outline only on a side it reaches round to: none below
  the axis of a plate's rounded top;
- a click (not a snap) takes it only where the view draws the corner: its
  line drawn up to it, and there ending or met by another line. The rim of a
  hidden hole on a plate's edge, which runs on past it, ends in no corner;
- it reaches as a corner on a circle seen edge on does (below): within a
  click's reach and at most a sixth of the line from it past the click, so
  that the rest of the line picks the circle or the round face;
- `snap` takes each line's middle too (`middle: true`), except where the click
  is nearer the round face's own axis, whose centre line it then goes onto.

**Which comes first** (`want` `any` and `dimension`, Auto, a linear
dimension): the nearest point within 2 mm of paper of the click, before an
edge, a face or a cut line, however near those are. Against a circle or an
arc:

- a centre and an extreme point that is no corner come first, as before an
  edge;
- any other point (an edge's end, a corner of a cut face) gives way to a
  circle or an arc that is nearer the click by more than the click's tie
  (0.25 mm of paper), so that a small fillet's arc, all of it within 2 mm
  of its ends, is picked by a click on it;
- but not close to a corner on a circle or an arc seen edge on, which the
  view draws as a straight line (a hole's rim in a section along the
  hole): there the point comes first within 2 mm of paper and at most a
  sixth of the line from the corner to its end past the click. A hole of 4
  at 2:1 is a line of 8 mm: within 1.33 mm of either end a click picks the
  corner, farther in the circle, and round its middle the circle's centre
  where the view draws the hole's centre line.

`datum` takes any point within 2 mm first, before a circle too.

**Points for a dimension's clicks only** (no `type`, the Dimension tool's
Auto, `want` `dimension`, and the types whose clicks take points:
`linear`, the baseline and chain series, `ordinate`; not other
annotations, nor a `want` given without a type other than `dimension`),
within 2 mm of paper where the view shows them:

- the crossing of each edge extension of two edges the view draws
  (`extension_crossing: true`; where a model corner lies on the crossing,
  the click takes the corner);
- the outer end of each line of a centre mark and both ends of each
  centreline the view draws (`center_end`: `center_mark` or
  `centerline`); where several round faces of one axis share an automatic
  centreline end, it is offered once, by the face whose own axis ends
  nearest it. A dimension on such an end measures from it and starts its
  extension line the drawing's extension gap (1 mm) beyond it; an end
  measured along its centreline includes the line's overhang past the
  part. A click on a centre mark's line away from its tips picks the
  circle's centre;
- the ends of a straight line drawn in the view that refers to the model
  (`"drawn_line": "line_end"`), where no point of the model lies there;
- the centre of a circle or an arc drawn in the view that refers to the
  model (`"drawn_line": "circle_center"` or `"arc_center"`), where the
  click takes no point of the model there; after a first pick its tangent
  points too (`"circle_point"`, `"arc_point"`, with `tangent`), a whole
  circle's by a held press only, as a model circle's. A held press also
  lists its points along the view's x and y, an arc's where its sweep
  reaches them.

**Extreme points offered to a click** (`want` `any`, `point`, `snap` or
neither): the extreme points of each silhouette along the view's x and y;
with `from` (a sheet point, the Dimension tool's first pick's) also those
of circles seen end on and round faces seen from the side along the view's
x and y, and of each of these and the silhouettes along the line from
`from` (its farthest and its nearest point), for an aligned dimension;
with `from_edge` (the first pick's straight edge, its two ends on the
sheet) also the extreme points along the edge's normal, both ways, of
circles and arcs seen end on, round faces seen from the side and
silhouettes: centre ± radius square to the edge (an arc that does not
reach that point gives its end nearest it). One where a pick's point
already is (an edge's end) is that pick. A whole circle's are listed by a
held press and taken by the right-click menu (`tangent`), not by a plain
click (it takes the circle); an arc's, a round face's and a silhouette's
are taken by a click. Its `seen` is `point`; alone it waits for a second
pick (`"alone": false`). An answer whose pick is an extreme point of a
circle, an arc or a round face along the far direction from the first
pick carries `"tangent": "far"` or `"near"`: from a straight edge along
its normal, the far way toward the round's centre; from a point along the
line from it through the centre (square to a round face's axis seen from
the side). The application names it so ("Tangent far point of Fillet1").

**A thread's lines** where the view draws them by ISO 6410 (its crest and
root lines seen from the side, its crest circle and its root's
three-quarter circle seen end on, `convention::ROOT_ARC_DEGREES`; dashed
where a wall hides it, not where the view leaves its hidden lines out) are
taken by a click of the Dimension tool's Auto (`want` `dimension`) when
nearer than the model's nearest pick by more than the click's tie: the
pick `{"body", "face", "drawn": {"kind": "thread"}}` ([Picks of drawn
lines](#picks-of-drawn-lines)), the answer naming it `"thread": "M40x3"`.
On a crest line, which is the bore's or the shaft's own, the model's pick
is taken.

**The line across a thread's end**, which a view draws from
the side across the thread's major diameter where no face ends the thread
(in a section and in a plain view; dashed where a wall hides it, not where
the view leaves its hidden lines out), is taken as the thread's lines are
by Auto, and by a linear dimension's click (`type` `linear`, `want`
`any`), when nearer than the model's nearest pick by more than the click's
tie: the pick `{"body", "face", "drawn": {"kind": "thread_end", "end":
"end"}}` ([Picks of drawn lines](#picks-of-drawn-lines)), the answer
naming it `"thread": "M40x3"` and `"thread_end": true` (the application's
"End Line of Thread M40x3 of …"). Where a face ends the thread (no line
drawn across its end) the face's edge is picked as before.

**Centre patterns and centre lines.** With no `type` (Auto) and with
`type` `radius` or `diameter` (`want` `round`), a click within 3 mm of
paper of a centre pattern's circle or arc picks it unless a model edge or
face is as near (a point within 2 mm still comes first for Auto):
`"seen": "circle"`, `"pattern_circle": true`. With `type` `angle` (`want`
`straight`), a click within 3 mm of a centre line the view draws (a
centre mark's line, a pattern's radial line where it is drawn, a
centreline, an edge extension's line, a straight line drawn in the view
that refers to the model) picks that line unless a straight edge is as
near: `"seen": "line"`, `"center_line": true` (or `drawn_line`), the
drawn line first in `items`, drawn thin. An edge extension (`want`
`line`) and a centre mark or pattern (`want` `circle`) pick model edges
only. A click on a line through a pattern's circle that the pattern does
not draw picks nothing there.

**Circles and arcs drawn in the view.** With no `type` (Auto) and with
`type` `radius`, `diameter` or `linear` (and `want` `circle` without a
type, the right-click menu's round), a click within 3 mm of paper of a
Circle or an Arc drawn in the view that refers to the model picks it
unless a model edge or face is as near: `"seen": "circle"`,
`"drawn_line": "circle"` or `"arc"`, its item in `items` with the pen
`thin`. With `type` `ordinate` (`want` `point`) such a click takes its
centre. One none of whose points refers to the model is not picked, nor is
any by another annotation's click.

**A held press** (`choices`) lists every distinct reference within the
click's reach that the `type` or `want` takes, each as the answer gives
the click's pick, with `name`, the body's name as the view shows it (its
occurrence's where it has one); the click's own pick first. Within reach
as a click takes it: a point within 2 mm of paper, an edge, a circle, a
round face or a cut line's piece within 3 mm, where the view shows it;
what is taken follows the want as the click's does (`dimension`, `any` and
`datum` points and wholes, Auto's centre pattern circles too;
`round`/`circle` circles and round faces; `straight`/`line` straight
edges, for `straight` the centre lines the view draws; `point` and `snap`
points, for `point` a circle's or a round face's centre within reach too;
`edge` model edges whole); with `from` the extreme points along the line
from it. It also lists what a plain click leaves out (seams, end-on edges,
rim points, unmarked centres, hidden and tangent lines and round faces the
view does not draw, each with its words), the extreme points of whole
circles, a thread's lines, and, for Auto, `linear` and `ordinate`, each
crossing within 2 mm of the press (3 mm for a `want` `point`) of two
edges picked whole within that reach, where both are drawn as visible
lines beside it (a step of 0.5 mm of paper along each), the view sees the
point and no edge ends there, nor the line of a round (`intersection`: `{"first": "edge" |
"circle", "second": "edge" | "circle", "one_body": bool, "second_name":
"Body5"}`, `items` the two edges' marks before the point's). A round
face's outline seen from the side crosses edges and other outlines the same
way and is an `edge` in the answer; the pick then names the
face with the `side` of its axis the outline lies on (a direction in the
body's coordinates) in place of its `edge`, on the pick itself or in its
`crossing`. One of a
kind: picks of one body (in one occurrence) that the view sees as the
same point, line, circle or axis (within 1e-6 mm) are one choice; another
body's never merge, nor a centre line the view draws with the model's.
Order: the click's pick, then the nearest (within the click's tie of 0.25
mm of paper as near), of those as near the ones on a visible line, then
the ones nearest the eye; at most 20. With `choices` the answer has
`choices` also when the click itself takes nothing (`"pick": null`) but
something undrawn lies within reach.

**The right-click menu's choice** (`tangent`: `center`, `near` or `far`)
answers for the circle, the arc or the round face a click at `at` finds
(as `want` `circle`): `center` its centre (a pick with `point` `center`);
`near` and `far` its tangent point nearest or furthest from the other
pick, `from_edge` else `from`. With none of them, or with `other` (the
other pick) a circle, an arc or a round face too, the pick keeps its side
([Near and far sides of two
rounds](#near-and-far-sides-of-two-rounds)). Refused: `the other pick lies
at the center: the circle has no near or far side from it`, and `tangent`
with `choices` (`a pick's tangent side is asked of one pick, not of a
list`). No round there: `"pick": null`.

**Snapping points** (`"want": "snap"`, the clicks of Line, Arc, Circle,
Rectangle, Section View's line and Break's sides): the nearest edge end,
straight edge's middle (`"point": "center"` of the edge) or circle's or
arc's centre within 3 mm of paper, any of them whether drawn or not; with
`"quadrants": true` (Line's, Arc's, Circle's and Rectangle's clicks and a
drawn item's end dragged) also the points of the circles and arcs the view
sees end on along the view's x and y (their quadrants; an arc's where its
sweep reaches them), where no edge's end already lies, as picks with
`extreme`; with none of them there, the click's foot on the nearest centre
line within 3 mm: a round face's axis seen from the side, a line of a
centre mark the view draws, and with `quadrants` a centreline
annotation's line, its pick the point along it with `along`
(`center_line: true`, the line first among its `items`; where the line's
pick cannot say so, the centre or the face). A circle or an arc seen end
on that `drawing_pick` gives (any `want`) lists its centre among its
`items` (`{"point"}`). A Break's click (`break`: `"horizontal"` or
`"vertical"`, with `want` `snap`) on a view in line with its parent along
that axis takes first a side of a band the parent takes out, within 3 mm
of paper of where this view shows that coordinate or of the parent's break
line for it (`seen` `"break_side"`, `pick` `{"break_side": {"view", "at",
"side": "start" | "end"}}`), else the view's points, else, while the
drawing's Snap to Grid is on, the click's coordinate along the direction
on the sheet's grid (`seen` `"grid"`, `pick` `{"grid": true}`;
`drawing_break_snap.rs`).

Code: `core/model-api/src/drawing_annotations.rs` (`pick_at_from`,
`pickable`, `candidates_and_outlines`, `extreme_candidates`,
`ClickDrawn`, `Undrawn`, `round_face_pick`, `PickQuery`,
`DrawingAnnotationsLocal::pick_choices`, `same_choice`, `resolve_found`,
`resolve_drawn`, `seen_edge`), `drawing_annotations/` (`detail_cuts.rs`,
`line_ends.rs`, `edge_crossings.rs`, `tangents.rs`, `cross_holes.rs`, `round_cuts.rs`,
`thread_picks.rs`, `pick_cache.rs`), `core/model-api/src/drawing_silhouettes.rs`,
`core/model-api/src/face_lists.rs`, `core/model/src/drawing/annotate_def.rs`
(`ViewPick`, `PickPoint`, `EdgeCrossing`, `Want`). Tests in
`core/model-tests/drawing-views/src/`: `click_drawn_tests.rs`,
`click_hidden_tests.rs`, `pick_list_tests.rs`, `tangent_tests.rs`,
`silhouette_tests.rs`, `detail_cut_tests.rs`, `edge_crossing_tests.rs`,
`cross_hole_tests.rs`, `fillet_radius_tests.rs`,
`edge_on_corner_7653_tests.rs`, `round_corner_7745_tests.rs`,
`sheet_pick_tests.rs`,
`chosen_dimension_tests.rs` (`a_click_on_a_rounded_tubes_long_line_dimensions_its_length`,
`a_corner_is_dimensioned_to_a_centre_marks_line`,
`the_corners_of_a_view_are_its_visible_edge_ends`), `pick_tests.rs`,
`pick_reuse_4888_tests.rs`, `extension_crossing_tests.rs`,
`center_end_tests.rs`; `core/model-tests/drawing/src/view_sketch_follow_tests.rs`
(`a_drawn_items_snap_takes_circles_quadrants_which_it_follows`);
`tools/cli/drawing-sheet-picks-reported-test.py`
(`cli.drawing_sheet_picks_reported`: a folded support's holes, slots and
bend arcs and the angle of two flanges by clicks worked out from the
`edges` and `flat_pattern` answers), `tools/cli/drawing-edge-crossing-reported-test.py`
(`cli.drawing_edge_crossing_reported`), `cli.drawing_pick_reuse_reported`,
`tools/cli/drawing-round-corner-reported-test.py`
(`cli.drawing_round_corner_reported`).

#### Picks of drawn lines

A pick may stand for a line the view or one of its annotations draws, with
`drawn` beside its body and edge or face (which name the circle or the
edge it is drawn for):

| `drawn` | What it is | Taken by |
|---|---|---|
| `{"kind": "pattern_circle", "pattern": 3}` | the circle through the centres of the circles of the `center_pattern` annotation 3 of the same view (an arc over them where it draws one), seen end on; the pick one of its circles, whole | radius and diameter dimensions (alone, Auto too, a diameter written `Ø60 B.C.`: `format.after` `B.C.` when no `format` is given), notes, datum labels, frames, finish symbols |
| `{"kind": "pattern_line", "pattern": 3}` | that pattern's radial line through the pick's circle, from the pattern's centre out past the circle's rim | angles (with another centre line or a straight edge, the arc about where their lines cross; two radial lines meet at the pattern's centre; one centre line alone measures nothing: `a center line alone measures nothing: ...`), notes, datum labels, frames, finish symbols |
| `{"kind": "center_mark", "arm": "right"}` (`up`, `left`, `down`) | one line of the centre mark of the pick's circle, from its centre toward that side of the sheet past its rim (an automatic mark or a `center_mark` annotation's), as far as its reach runs it, over its gaps and dots; with `"point": "end"` its outer end | whole: angles, notes, datum labels, frames, finish symbols; its end: linear and ordinate dimensions |
| `{"kind": "centerline", "centerline": 4}` | the line the `centerline` annotation 4 of the same view draws (its axis, halfway between its edges, or through its two centres, run on past them, its reach included); the pick its first; with `"point": "start"` or `"end"` its first or second end (a curved slot's centre arc has none) | as a centre mark's line |
| `{"kind": "axis_centerline"}`, with `"point": "start"` or `"end"` | beside a round face seen from the side (`face`, no `edge`): an end of the view's automatic centreline through its axis (its round faces of one axis joined), `start` the end beyond the face's axis start; with `"mark": 4` the centreline the `center_mark` annotation 4 draws on that face, its reach included. Always picked by an end (`the centerline of a round face seen from the side is picked by its start or its end`) | linear and ordinate dimensions |
| `{"kind": "edge_extension", "extension": 5}` | where the two lines of the `edge_extension` annotation 5 of the same view cross, beside the body and the edge of its **first** pick, no `point`, `on_face` or `on_cut` (`where an edge extension's lines cross is picked by its first edge alone`): a point, in the model on the first edge's line | linear and ordinate dimensions (from or to a corner, a centre, a straight edge, another crossing), notes, datum labels, frames, finish symbols; an angle, a radius and a diameter refuse it (`where an edge extension's lines cross is a point: an angle, a radius or a diameter does not measure to it`) |
| `{"kind": "extension_line", "extension": 5}` | the line of an `edge_extension` of the same view along one of its edges, as far as the extension runs it (one edge from its length before its start to past its end, two from the edge's far end to 2 mm past their crossing) | angles |
| `{"kind": "view_line", "line": 9}` | a straight line drawn in the view, on the body and the edge or face of one of its points' references (a line none of whose points refers to the model is not offered); with `"point": "start"` (its `from`) or `"end"` (its `to`) that end where it is drawn | whole: angles and linear dimensions (measured to its middle along the view's x or y, square to it when aligned; Auto on the line alone measures its length); its end: linear and ordinate dimensions |
| `{"kind": "view_arc", "arc": 7}` | a circle or an arc drawn in the view (the item 7 of type `arc`), seen end on, on the body and the edge or face of the first of its points' references (its centre's, its start's, its end's; one none of whose points refers to the model is not offered); with `"point": "center"` its centre, with `extreme` its tangent point that way | whole: radius and diameter dimensions (Auto on it alone: a circle's diameter, an arc's radius, with no text of its own), and linear and ordinate dimensions, measured from its centre; its centre and tangent points: linear and ordinate dimensions |
| `{"kind": "thread"}` | on a thread's threaded face picked whole (the face the `threads` query names): the thread's major diameter, seen from the side as a round face's axis over the thread's length (what a section's plane leaves of it), seen end on as its major circle | diameter dimensions (`a thread's lines are measured by a diameter dimension`); picked by its face alone (`a thread's lines are picked by its threaded face alone`) |
| `{"kind": "thread_end", "end": "end"}` (`start`) | on a thread's threaded face picked whole: the straight line the view draws from the side across the thread's major diameter (a tapering thread's diameter there) at that end of the thread's axis (the `threads` query's `start` or `end`), where no face ends the thread | linear dimensions (measured to its middle along the view's x or y, as a line drawn in the view; from a face's line parallel to it, the thread's length) and angles; Auto on it alone makes the thread's diameter, as `thread` does; others refuse it (`the line across a thread's end is measured by a linear dimension or an angle`); picked by its face alone (`the line across a thread's end is picked by its threaded face alone`) |

Each is found again on every draw from what draws it, so a dimension on
it follows the model, the pattern, the line's reach edits (Link Ends too)
and the drawing's `center_reach`; a whole line resolves to the line with
its ends moved. It is broken, with words for a person, when what draws it
is gone: `the center pattern it is drawn by is gone`, `the centerline it
is drawn by is gone`, `the center mark it is drawn by is gone` (its
annotation deleted and no centre mark drawn on the circle any more), `the
view no longer draws its automatic centerlines`, `the edge extension
whose lines crossed there is gone`, `its edge extension runs one edge on:
no two lines cross`, `the edges are parallel: their lines do not meet`
(also when one is no longer straight),
`the line drawn in the view is gone`, `the circle or arc drawn in the
view is gone`, `no point of the circle or arc drawn in the view refers to
the model any more` (moved off what it followed), `the points the circle
or arc drawn in the view refers to are no longer in the view`, `the thread
whose lines the
dimension was picked on is gone` (also a view that sees the thread at a
slant), `the thread whose end line the dimension was picked on is gone`,
`the view draws no line across that end of the thread: a face ends the
thread there`. A centre mark, a centreline, a centre pattern, an edge extension,
a table, a balloon, a hole callout, a weld symbol and an edge break symbol
take no `drawn` pick (`a centerline is of the model's edges and faces, not
of a center line or a center pattern's circle`). Refused besides:
another point of a drawn line (`a center mark's line is picked whole or by
its outer end`, `a centerline is picked whole or by its start or its end`,
`a line drawn in the view is picked whole or by its start or its end`), an
end on other kinds than a linear or an ordinate dimension (`the end of a
center mark or a centerline is a point a linear or an ordinate dimension
measures from`, `the end of a line drawn in the view is a point a linear
or an ordinate dimension measures from`), a whole drawn line on other
kinds than an angle or a linear dimension (`a line drawn in the view is a
reference of an angle or a linear dimension only`). A circle or an arc
drawn in the view is likewise refused in words: whole on other kinds (`a
circle or an arc drawn in the view is a reference of a radius, a diameter,
a linear or an ordinate dimension only`), its centre or a tangent point on
other kinds than a linear or an ordinate dimension (`the center of a circle
or an arc drawn in the view is a point a linear or an ordinate dimension
measures from`), another point of it (`a circle or an arc drawn in the view
is picked whole or by its center`), and its radius or diameter on a view
that looks at the model from an angle (`the view looks at the model from an
angle: the size of a circle or an arc drawn in it would be foreshortened`).
The points of what is drawn in a view refer to the model, never to a drawn
circle or arc (`its points refer to points of the model, not of a circle or
an arc drawn in the view`). A copied sheet maps the ids to the copy's.

A line drawn in the view is found once per draw of the view, whatever
refers to it: a chain of lines, each on the ends of the one before, costs
in proportion to its length (`drawing_annotations/drawn_lines.rs`, which
counts the lines worked out in `drawn_lines_found`; test
`core/model-tests/drawing/src/drawn_line_chain_6724_tests.rs`). Which lines
refer back to themselves is found for all of the view's lines in one pass
over them and their references (`drawing_annotations/line_loops.rs`, which
counts the lines it looks at in `drawn_lines_looked_at`; test
`core/model-tests/drawing/src/drawn_line_loops_6825_tests.rs`).

Code: `core/model/src/drawing/annotate_def.rs` (`Drawn`, `MarkArm`,
`Drawn::takes_end`, `is_center_end`, `ViewPick::check`,
`AnnotationType::takes_drawn`, `ViewAnnotation::check`),
`core/model/src/drawing/sheet_copy.rs` (`remap_pick`),
`core/model-drawing/src/annotate.rs` (`pattern_circle`, `pattern_span`,
`centerline_ends`, `extension_crossing`, `extension_line`),
`core/model-api/src/drawing_annotations.rs` (`resolve_drawn`,
`pattern_seen`, `drawn_candidates`, `center_mark_lines`,
`axis_centerline`, `check_center_marked`, `center_end_candidates`,
`crossing_candidates`, `sheet_line_candidates`),
`core/model-api/src/drawing_annotations/view_arcs.rs` (circles and arcs
drawn in the view). Tests:
`core/model-tests/drawing-views/src/bolt_circle_tests.rs` (six holes on a
60 mm circle: the circle's diameter 60 with `B.C.` by Auto and Diameter,
60° between neighbouring radial lines, angles with a centre mark's line,
a centreline and an edge, both following the pattern's radius changed to
40, broken when the pattern is deleted), `center_end_tests.rs`,
`extension_crossing_tests.rs`, `angle_follow_4612_tests.rs` (an angle on
an edge extension's line and one on a line drawn from a chamfer's end
following a steeper chamfer, a moved view and a 2:1 scale),
`view_line_axis_5003_tests.rs`, `circle_dimension_6705_tests.rs` (a pitch
circle drawn from a pattern's centre to one hole's: Auto, Diameter and
Radius, `Ø60 PCD` following the holes to `Ø80 PCD`, saved, on a copied
sheet, exported, broken when the circle is deleted; an arc's radius;
centres and tangent points; the refusals) and
`thread_dimension_tests.rs`.

### Dimensions

#### Dimensions chosen by their picks

`"type": "dimension"` (the application's Dimension tool with its Type
Auto, the default) makes the dimension its picks choose, stored as the
type chosen (`linear`, `radius`, …), so files keep their form; with
`series` it is a series of `linear` ones.

| Picks | Makes |
|---|---|
| one circle (whole) seen end on or from the side, or one round face seen from the side | `diameter` |
| one arc | `radius` |
| one straight edge | `linear` from its `start` to its `end` (two picks of it are kept: its length); on a detail whose circle cuts it, between the ends the view draws (`detail_start`, `detail_end` where the circle cuts it off) |
| one piece of a section's cut line (`on_cut`) | `linear` from the piece's `start` to its `end`, as a straight edge's |
| one or both cut lines of a round face cut along its axis, or one and the face | `diameter` of the face picked whole, drawn across its axis seen from the side; refused when the section leaves too little of the face behind to see it from the side (`the round face the section cuts is not seen from the side: …; dimension it in a view that sees it whole`) |
| one piece of a torus's or a sphere's cut in a section through its axis | `radius` of an arc, `diameter` of a whole circle |
| two lines along the two outlines of one round face seen from the side, either side of its axis | `diameter` of the face picked whole, written with Ø (below) |
| a centre pattern's circle | `diameter`, `Ø60 B.C.` |
| a thread's lines (`drawn` `thread`), or a threaded face's own lines (one pick of the face whole or of its cut line in a section, both its cut lines, its two outlines, or a whole circle of its edges seen end on centred on the thread's axis) | `diameter` of the thread, written as its designation ([Radii and diameters](#radii-and-diameters)) |
| the line across a thread's end alone (`drawn` `thread_end`) | `diameter` of the thread, as a click on its other lines; with a second pick it is a straight line (`linear` from a line parallel to it, `angle` with one that crosses it) |
| a straight line drawn in the view alone (`drawn` `view_line`) | `linear`, its length between its ends |
| a circle or an arc drawn in the view alone (`drawn` `view_arc`) | `diameter` of a circle, `radius` of an arc, with no text of its own (`Ø60`; `format.after` adds `PCD`) |
| a bend line of a Flat Pattern view alone | `linear`, its length from its start to its end |
| a straight edge and an extreme point along its normal | `linear` square to the edge wherever it is placed (vertical for a horizontal edge, horizontal for a vertical one, aligned for a slanted one) |
| two straight edges that are not parallel (on a view seen from an angle: none); a circle or an arc seen edge on, and a free-form edge drawn as a straight line, count as that line | `angle` |
| any other two | `linear` |

**The two outlines of a round face.** A pick lies along an outline when
it is a straight edge whole that runs along the face's axis at its radius
and lies inside the round surface (a seam, or the edge where a round face
split in pieces goes on as another face of the same cylinder: one axis,
one radius; an edge where a flat face meets the round one, a slot's side
or a tangent edge, is the flat face's line and is left out), a piece of
the face's cut line on a section, or the face itself picked whole. The
view must see the face from the side, and the two lines lie at its radius
from its axis as the view sees it, on opposite sides of it, within the
import's geometric tolerance (0.01 mm). Two lines of different round
faces, or of a round face and another face, stay a `linear` distance;
`"type": "linear"` on the outlines keeps the distance between them,
without Ø (`format.prefix` gives it one).

The same pick twice is one pick, so a circle or an edge picked twice
gives its own dimension, never 0 mm; two picks on one point (a circle and
its own centre) are refused (`the picks lie on one point`), as are a point
alone (`a point alone measures nothing`), a section's cut face picked
whole, without `on_cut` (`a cut face picked whole spans its gaps`), and
more than two picks (a baseline or a chain takes them). `drawing_pick`
asked with neither `type` nor `want` (Auto) says whether its pick makes
such a dimension alone, `"alone": true`, else `"alone": false` and
`next`, the refusal's words: the application then waits for a second pick
and says so, instead of placing. A dimension of a type of its own
(`linear`, `angle`, `ordinate`, …) takes its picks as given; the
application drops a pick its tool already has (`Drawing pick: picked
already`). [`drawing_snap`](#drawing_snap) answers what the placing click
makes (`type`, `along`, a linear one's `ends` and `direction`), for the
application's preview; its `type` says `diameter` as soon as the second
pick makes one.

Code: `chosen_dimension` in `core/model-api/src/drawing_annotations.rs`,
`core/model-api/src/drawing_annotations/round_outlines.rs` (`across`).
Tests: `core/model-tests/drawing-views/src/chosen_dimension_tests.rs` (on
a plate's top: a hole's diameter, a slot side's radius, an edge's length
placed above, beside, between and beyond, an angle, parallel edges'
distance, a hole to an edge aligned, the slot's centre to a hole by the
placing click, the same pick twice, picks on one point, the `drawing_snap`
answer, the slot's centre arc, snapping points; a section's cut edge
alone the length of the piece under the click),
`core/model-tests/drawing-views/src/round_outline_tests.rs` (a round face
split along its outlines in a top view: Auto on its two edges, either
order, and on one with the face, Ø9; Linear 9 without Ø; a line of another
face on the outline's line, and edges where flat faces meet the round
one, a distance), `cross_hole_tests.rs` (a cross hole of diameter 9 in a
section along its axis: Auto on one cut line, on both or on a click there,
and a Diameter on one, make a diameter of 9 on the face picked whole; the
same in a detail view of the section; in the front view a Diameter, Auto
and a Center Mark take it), `fillet_radius_tests.rs` (Radius, Diameter and
Auto on either side's arc of a fillet cut through its axis, the section's
line on the axis and 0.4 µm off it) and `tangent_tests.rs`.

#### Linear and ordinate dimensions

A linear one's `along` (unless given) follows its placing click `at`, as
a sketch's dimensions do (`mitcad_model_drawing::annotate::placed_along`):
placed above or below its picks' points (between them along x, beyond
them along y) `horizontal`, beside them `vertical`, between them both
ways or beyond them both ways `aligned` (square to a straight edge
picked, else along the line between them); points level or plumb measure
along that axis wherever it is placed; without `at`, the axis they lie
further apart along; on a view seen from an angle, `aligned`. An aligned
linear dimension with a straight edge measures square to it
(`linear_axes`).

`series`: `"baseline"` makes a linear dimension from the first pick to
each other one, their lines 7 mm apart; `"chain"` from each to the next,
in a row. Each is its own annotation (`annotations` of the result), in
one undo step `Add 2 dimensions to Drawing1`.

An **ordinate** measures along its `along` (Horizontal when left out),
never where the click lies: the click only places its value, at the level
its `line_offset` gives. Several ordinates from one origin are separate
`add_drawing_annotation` commands with the same first pick: each its own
undo step, its own `along` and its own signed value, kept as placed when
later ones are added along another axis. `drawing_snap`'s answer to an
ordinate's placing click gives `ends` (its origin and the point it
dimensions, sheet mm) and `direction` (the axis it measures along, a unit
vector on the sheet, as turned with its view), so that the preview draws
its line from the point across the axis to the click's level
(`made` in `core/model-api/src/drawing_spacing.rs`, `ordinate_axes` in
`annotate.rs`; `ordinate_series_tests.rs`,
`tools/ui-drawing-ordinate-series-test.sh`).

**On the grid.** `add_drawing_annotation` takes `on_grid` (true): while
the drawing's Snap to Grid is on, a `linear` dimension's line goes through
the point of its view's grid nearest `at`, and its text, left in the
middle (the click between its extension lines), goes along its line to
the grid's line across it nearest that middle: a horizontal or a slanted
line's text to a grid x, an upright one's to a grid y (its
`text_offset`). The text stays where it is placed when the click is beyond
an extension line, when its value is drawn past the line's end for want
of room (ASME), when the middle is on the grid already, and when the
grid's line nearest the middle lies past an extension line. Each
dimension of a baseline or chain series gets its text so. Other types
take `at` as given. Left out or false (the application's Alt or Shift),
or with Snap to Grid off, the text stays in the middle
(`mitcad_model_drawing::grid::linear_text`; its test is in `grid.rs`).

**Extension lines.** Every extension line of a drawing stands off what it
starts from by the drawing's Extension Line Gap (`edit_drawing`'s
`extension_gap`, paper mm, 0 to 10, 1 when unset: [Drawing settings that
annotations follow](#drawing-settings-that-annotations-follow)): linear
and aligned dimensions (also a radius or a diameter across a round face
seen from the side), ordinate dimensions, angular dimensions' rays, edge
extensions (one edge run on, or two to their corner), the run-on lines of
datum labels, feature control frames, surface finish and weld symbols,
and the dimensions a view retrieves from sketches. The overall dimensions
an export without a stored drawing adds (`compose::compose` by
`DrawingOptions::dimensions`) keep 1 mm. When an end of a linear, aligned
or ordinate dimension is a circle's centre (a circle picked, its centre
or a point there) that a centre mark of the view marks (its automatic
centre marks while they are on, or a shown `center_mark` annotation on
the circle seen end on) and its extension line runs along one of the
mark's arms within a degree, the line starts at that arm's tip plus the
gap: the rim, 2.5 mm, the arm's own reach and the drawing's
`center_reach` (`annotate::center_mark_arms`). Otherwise (across the
arms, no mark, a mark hidden) it starts at the centre plus the gap. The
measured value stays the centre's. Where the dimension line's foot lies
within the arm and its gap, no extension line is drawn. A pick of an
arm's outer end is a point of its own and starts the gap off that end.
The sheet's groups carry the lines, so picks on them, a dimension's drag
preview, print and every export show the same lines (`Frame::extension_gap`,
`Frame::marks`, `MarkTips`, `extension_start` in `annotate.rs`;
`ViewAt::extension_gap`, `ViewAt::mark_tips`, `marks_drawn` in
`drawing_annotations.rs`; tests `core/model-drawing/src/extension_gap_4359_tests.rs`,
`core/model-tests/drawing-views/src/extension_gap_tests.rs`).

#### Angles

Two lines make four sectors at their crossing: an angle dimension
measures one of them, kept in the annotation as `reverse_a` and
`reverse_b` (each left out when false): its rays from the crossing run
towards each pick's far end, the first reversed (away from it, along the
line's extension past the crossing) with `reverse_a`, the second with
`reverse_b`. Its value, arc (ISO) or broken arc with the level value
(ASME), arrows, extension lines and run-on all follow the sector. Without
the fields it measures towards both far ends.

```json
{"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "angle", "picks": [[150, 165], [158, 163]], "at": [166, 163]}
{"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "angle", "picks": [[150, 165], [158, 163]], "reverse_a": true}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3, "supplementary": true}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3, "reverse_a": false, "reverse_b": true}
```

- Added: the placing click `at` chooses the sector it is in, as the
  sketch's angle dimension does (`at − corner = s·r1 + t·r2` with the far
  ends' rays, a ray reversed where its factor is negative;
  `annotate::placed_sector`); `reverse_a`/`reverse_b` given set it
  instead. On another type they are refused (`only an angle dimension
  measures another corner of its lines`).
- Edited: `reverse_a`/`reverse_b` set either ray; `"supplementary": true`
  (Flip to Supplementary Angle) reverses one ray, so the value becomes 180°
  less: of the two sectors beside it, the one whose middle lies nearer the
  value as drawn (its text offset along the arc); where both are as near,
  the ray already reversed, else the first (`annotate::flip_supplementary`),
  so a second flip of a value left where it was gives the first sector
  back. Not with `reverse_a` or `reverse_b`. A `move` (a drag) and an `at`
  keep the sector.
- `drawing_snap` of an angle's placing click answers the sector the click
  would measure: `corner` (sheet), `rays` (unit, sheet) and
  `reverse_a`/`reverse_b`.
- The picks: two straight edges, circles or arcs seen edge on, free-form
  edges drawn as straight lines, centre lines the view draws, edge extensions' lines and straight lines drawn in
  the view ([Picks of drawn lines](#picks-of-drawn-lines)), found again on
  every draw, so the angle follows the model. An angle's arc keeps a radius
  of 2 mm at least.
- A circle or an arc seen edge on (a corner round's arc at a flange's end,
  a hole's rim or a turned part's end from the side) is the straight line
  the view draws: a whole circle's over its diameter, an arc's over its
  reach. Its rays, extension lines with their gap and sectors are a
  straight edge's there (`annotate::drawn_straight`). A circle seen end on
  or tilted (drawn as an ellipse) is no such line: the Angle type does not
  pick it, Auto makes a `linear` dimension of it and an edge, and an
  `angle` on it is refused (`an angle is between two straight edges`).
- A free-form edge (an ellipse, a spline) picked whole is a straight edge
  where the view draws it as one: where every point along it lies within
  0.01 mm of its chord in the view (`annotate::curve_seen_as_chord`, on the
  points of [Edges that are no circles seen on a
  circle](#bend-edges-seen-on-a-circle)).
  A corner cut round on a bent flange is one, seen along the bend: an
  ellipse in the flange's plane, which lies along the line of sight. The
  Angle type picks it, a held press lists it, Auto makes an `angle` of it
  and an edge that crosses it (`linear` where they are parallel), and it is
  a straight edge for what else takes one by a click (an auxiliary view, a
  reference edge, an edge extension). It is `line` in `seen`, as before.
  Drawn curved, seen as a point or running on past one of its ends in the
  view, it is none. An angle on one the model or the view turns so that it
  is drawn curved is broken, with the refusal's words.
- A model angle shown on a drawing is laid out from the directions its
  annotation keeps (`layout_angle`), the far ends of its rays.

Code: `ViewAnnotation::reverse_a`, `reverse_b` (`annotate_def.rs`),
`angle_rays`, `placed_sector`, `place_sector`, `flip_supplementary`,
`ray_arm` (`annotate.rs`). Tests: `core/model-drawing/src/angle_sector_4500_tests.rs`,
`core/model-tests/drawing-views/src/angle_follow_4612_tests.rs`; on a circle
seen edge on: `core/model-drawing/src/angle_edge_on_6126_tests.rs`,
`core/model-tests/drawing-views/src/angle_edge_on_6126_tests.rs`,
`cli.drawing_angle_edge_on_circle`; on a free-form edge drawn as a straight
line: `core/model-drawing/src/annotate_curve_chord_6832_tests.rs`,
`core/model-tests/drawing-views/src/angle_free_form_6832_tests.rs`,
`cli.drawing_angle_free_form_edge`.

#### Radii and diameters

End on, a radius or a diameter is a line from the centre (across for a
diameter) to the rim, run on to its text on a shoulder; its text is kept
from the centre. From the side (a circle seen edge on, a round face seen
from the side) it is drawn as a linear dimension across it, and its drag
(`move`, and `drawing_snap`'s answer for it) moves it as a linear
dimension's does: the drag's part across the line moves the line
(`line_offset`), its part along the line moves the value along it
(`text_offset`'s along part), also past either extension line, the line
run on to it, under ISO and ASME. The drag starts from where the
dimension is drawn: a line placed by itself (no `line_offset`; beyond the
face's end) from that place, and under ASME a value that does not fit
between the feet, drawn beyond the line's end, from there. A circle seen
end on drags its text from the centre (`moved`, `side_on`, `round`,
`asme_drawn_between` in `annotate.rs`; `core/model-drawing/src/annotate_side_on_drag_tests.rs`).

A radius seen from the side runs from the axis to the rim on the half its
placing click lies on (above or below the axis as the view shows it), and
a drag of its value across the axis takes it to the other half; the file
keeps the half (`other_half`). An arc seen from the side keeps its radius
on a half it reaches ([A dimension's hidden
end](#a-dimensions-hidden-end)).

**A thread's diameter.** On a thread's pick (Auto, or `diameter`) the
diameter's extension lines lie on the major diameter's lines (an
internal thread's roots, an external one's crests), and its words are
the thread's designation as the `threads` query, the thread table, Hole
Callout and the hole table write it (`M40x3`), in place of the value's
number, with no prefix while `format.prefix` is unset (no Ø); the
annotation's `measured` (what Replace Value takes the place of) is that
designation, its `value` the major diameter (40). `format.before`,
`format.after` (`-6H`), `format.replace` (`M40`), `format.prefix` and the
tolerance work as on any dimension. `type` `diameter`, `linear` and the
others on the bore's or the shaft's own lines measure what they pick (Ø36
on a bore of 36 under an M40x3). Code: `drawing_annotations/thread_picks.rs`
(`resolve`, `nearest`, `threaded`, `designation`), `value_text_as` in
`core/model-api/src/annotations.rs`. Tests:
`core/model-tests/drawing-views/src/thread_dimension_tests.rs` (Auto on a
shaft's M10x1.5 root line from the side and on its root circle end on, on
a bore's M40x3 root line, the face itself, the Diameter type, a new size
and the thread removed).

#### Arrows inside or outside

A dimension's arrows sit inside, between its feet, pointing out, or
outside them, pointing in, the dimension line run on an arrow's length and
2 mm past each foot (ISO 129-1 and ASME alike).

- **Auto** (no `arrows`): outside where the line is shorter than two
  arrows and 1 mm (7 mm of paper), and under ASME where the value in line
  leaves an arrow no room ([ASME layout](#asme-layout)); else inside. A
  diameter of a circle or an arc seen end on follows the same rule on its
  sheet diameter: a Ø13 hole at 1:2 (6.5 mm on paper) has both arrows
  outside the rim, pointing in, the line run on beyond the rim opposite
  the value on its own and towards the value along its leader (as far as
  the leader runs that way: to the value, or the radial run of an arc's
  leader). An angle in Auto keeps its arrows inside. A radius takes no
  choice.
- **`arrows`**: `"inside"` or `"outside"`, kept in the file (left out for
  Auto). Taken by a linear dimension (horizontal, vertical or aligned), a
  diameter (seen end on or from the side) and an angle; anything else
  refuses it (`only a linear, a diameter or an angle dimension has its
  arrows inside or outside by choice`; a text note: `a text note has a
  text, a place and a height only`). `edit_drawing_annotation` sets it or
  sets it back to Auto (`"arrows": null`), one undo step (`Edit dimension
  3 of Drawing1`); other edits keep it. An ASME dimension on an upright
  line too short for its value (its value on an elbow) set to Inside keeps
  the line run on from its end to the elbow. An angle set to Outside has
  its arrows beyond the arc's ends, pointing in, the arc run on past each;
  where that run-on would close the arc into a circle, its arrows stay
  inside.

Code: `ArrowSide`, `ViewAnnotation::arrows`, `outside_arrows`,
`AnnotationType::takes_arrows` (`annotate_def.rs`), `dimension_line`,
`unidirectional_text`, `round`, `diameter_end_on`, `angle`
(`annotate.rs`), `too_short_for_arrows` (`compose.rs`). Tests:
`core/model-drawing/src/annotate_arrows_tests.rs` (a Ø13 circle at 1:2
outside, its run-on, ISO and ASME; a Ø40 at 1:1 inside; Inside and Outside
forcing a diameter seen end on and from the side and a linear dimension of
room and of none; an angle's arrows outside with its arc run on; a radius
refused a choice), `core/model-tests/drawing/src/arrow_side_4120_tests.rs`.

#### A dimension's value

- **Its words** are the model's annotations' ([`annotations`](#annotations-1)'s
  `label`), in the sheet's length unit and the drawing's decimals unless
  its own `format.decimals` (clearing it takes the drawing's again), and
  the drawing's Decimal Separator ([A drawing's Decimal
  Separator](drawing-views.md#the-decimal-separator)).
- **Several lines.** A drawing's linear, angle, radius, diameter and
  ordinate dimensions write their own texts on lines of their own where
  they have line breaks (the model's annotations write them on one line).
  `format` keeps a line break at the end of `before` and at the start of
  `after` and every line break inside `before`, `after` and `replace`;
  spaces at their ends are trimmed. A break at the end of `before` puts its
  text on lines above the value, one at the start of `after` puts its text
  on lines below it; a break inside a text starts a new line there. The
  value and its tolerance are worked out while `replace` is null. Each line
  is a text of its own in the dimension's group (so every export writes
  the lines as the sheet draws them); the line with the value carries its
  stacked tolerance. ISO: the lines stack away from the dimension line,
  the angle's arc or the callout's shoulder in reading order, the last
  line where a single line stands, each centred on the others (a
  callout's and an ordinate's starting or ending in line with them); an
  ordinate's lines are centred on its leader. ASME: the lines are centred
  where a single line is, and the dimension line, the arc's break and the
  clearances that decide whether the value fits take all of them; a
  radius's or a diameter's callout beside its shoulder keeps its first
  line level with the shoulder and the others below it (`value_text`,
  `dimension_label_with` in `annotations.rs`; `ValueText::parts`, `lines`,
  `ordinate` in `annotate.rs`; `core/model-drawing/src/annotate_multiline_tests.rs`,
  `core/model-tests/drawing/src/dimension_lines_3664_tests.rs`).
- **Its own unit and alternate units** (`format`; the model's annotations
  take them too): `length_display`: `decimal` (of its sheet's unit),
  `fractional_inches`, `feet_inches`, or `mm`, `cm`, `m`, `in`, `ft`
  (decimals in that unit, with the format's `decimals`); `null` or left
  out: its sheet's. `fraction_precision`: 2, 4, 8, 16, 32 or 64; `null`:
  the drawing's. `alternate_units`: `null` or left out: the drawing's
  (`edit_drawing`'s `alternate_units`, off unless set; an annotation in the
  3D view has none); `off`: none, whatever the drawing shows; else the
  length written again after its own,
  in a unit (`mm`, `cm`, `m`, `in`, `ft`: up to two decimals and the unit,
  the drawing's decimal separator, no leading zero for inches under ASME)
  or a fractional display (at its Fraction Precision): `12 mm / .47 in`,
  `12 mm / 1/2"`. Both values then name their unit. `decimal` is refused
  (`alternate units are a unit (mm, cm, m, in, ft) or a fractional
  display`). Not written after a Replace Value text, a thread's
  designation or an angle, nor beside Limits sizes. A length written as
  fractions has no unit after it; tolerance deviations and symmetric
  tolerances stay decimals of the unit (`1 5/8" ±0.005`); angles stay in
  degrees; ASME's inch rules and the Decimal Separator apply to decimal
  values (`dimension_label_as`, `alternate_text` in `annotations.rs`;
  `core/model-api/src/annotations_fractional_5022_tests.rs`). The
  drawing's own length display: [Drawing settings that annotations
  follow](#drawing-settings-that-annotations-follow).
- **In the `drawing` query** a dimension's `label` writes its lines with
  ` / ` between them (`2x Ø.5 / THRU ALL`), as a hole callout's and a
  note's; `measured` is the value as the sheet writes it without its own
  texts (its prefix, value and tolerance, `40 ±0.1`, what a
  `format.replace` stands in place of); `value` its value (mm or radians);
  its `box`, and the box of the group that draws it, take every line.

#### ASME layout

Under ASME (the drawing's `standard`, [Drawings: the dimensioning
standard](drawing-views.md#the-dimensioning-standard):
values written horizontal, reading from the bottom of the sheet; in
inches without a unit and without a leading zero) the dimensions are laid
out as ASME has them; ISO drawings keep their layout.

- **Radius and diameter of a circle seen end on**, the text outside the
  circle: the leader from the rim (or across the circle) ends at its bend
  (`text_offset` from the centre) in a horizontal shoulder 3 mm long, and
  the text sits beside the shoulder's end, the text gap (1 mm) between,
  its first line's letters centred on the shoulder and further lines 1.6
  letter heights apart below it. The shoulder and the text go right when
  the bend lies right of the centre, else left, so a drag (`move`) across
  the centre turns them over. A value's lines are split at the line breaks
  of its own texts (`format`'s `before`, `after`, `replace`): the value's
  line takes the stacked tolerance and the
  first line of `after`. A drag of an arc's callout without a text offset
  starts from where it is drawn (out from the arc's middle). The text
  inside the circle stays on its line.
- **Hole callouts** end their leader the same way: from its bend (from
  the hole's centre on a circle seen end on, from the arrow on a wall seen
  from the side) a horizontal shoulder 3 mm long runs away from the arrow,
  and the callout's lines sit beside its end, the text gap between: the
  first line's letters centred on the shoulder, the others 1.6 letter
  heights apart below it, starting there when the shoulder runs right,
  ending there when it runs left. The arrow stays on the rim where the
  line from the bend to the centre meets it, or on the wall where it was
  picked. A drag's preview and the exports are laid out the same way. ISO
  drawings keep the shoulder under the whole text with the lines standing
  on it. The callouts the automatic dimensions put above a view keep their
  layout (`lay_out`'s hole callout, `leader_beside`;
  `core/model-drawing/src/annotate_callout_tests.rs`).
- **Arrows outside to keep the value in line.** A linear (or aligned)
  dimension's value that fits between the feet of its line with the text
  gap on each side stays in the line's break; when the arrows have no room
  beside it (the text's box and gap come within an arrow's length of a
  foot, or the line is shorter than two arrows and 1 mm) they go outside,
  pointing in, with their short lines beyond the feet. A value moved with
  `text_offset` follows the same rule where it sits on the line.
- **A value past the line's end.** A value that does not fit between the
  feet is drawn beyond the line's end, past an arrow, the line run on to
  it. A drag of such a dimension without a `text_offset` (`move`, and
  `drawing_snap`'s answer for it) starts from where the value is drawn, as
  far beyond the end as the value's width in its own letters (`height`,
  else the drawing's) takes it: a drag of nothing leaves the value where it
  is, and the value follows the pointer from there (its `text_offset` gets
  the along part that keeps it in place, plus the drag's along part). A
  value that fits, a short upright line's elbow and every ISO dimension
  start their drag from the line's middle (`annotate::moved` with the
  dimension's words; `linear_feet`, `asme_drawn_along`, `value_words`).
- **Short vertical dimensions on an elbow.** A line within 15 degrees of
  upright too short for its value between its feet has its arrows outside
  and its value on an elbow: the line runs on past its upper end to a bend
  an arrow's length and 2 mm beyond the foot (the lower end when
  `text_offset`'s along part is below minus that reach; a larger along
  part takes the bend farther out), then a horizontal shoulder (3 mm, or
  longer when `text_offset`'s across part asks for more room) to the side
  away from the picks, or to the side the across part gives (positive:
  left, negative: right, as along the line it is the text's left), and the
  value beside its end, its box's middle level with the shoulder. Other
  directions keep the value beyond the end along the line. Retrieved
  sketch dimensions and the automatic overall dimensions follow the same
  rules.

The same groups serve the drawing editor and every export (PDF, SVG, DXF,
DWG). Code: `core/model-drawing/src/compose.rs` (`fits_in_line`,
`arrows_outside`, `dimension_arrows`, `elbowed`, `elbow_line`,
`ASME_SHOULDER`), `annotate.rs` (`round`, `unidirectional_text`,
`ValueText::lines`, `ValueText::write_beside`, `end_on_shift`). Tests:
`core/model-drawing/src/annotate_asme_leader_tests.rs` (radius and
diameter, one and three lines, either side, a drag across the centre, an
arc's drag; short vertical dimensions with and without room for the value
in line, the elbow on either side and below, ISO unchanged, a retrieved
sketch dimension), `annotate_asme_tests.rs`, `annotate_asme_drag_tests.rs`
(a drag of 0 mm and of 5 mm past the end, either end and an aligned line,
a value that fits, ISO unchanged), and
`core/model-tests/drawing-views/src/asme_leader_tests.rs` (through the
JSON api: a radius placed and dragged across the centre, a short
vertical dimension on its elbow, the `drawing` query's texts at
the places the PDF export writes them, the picks kept, a value past its
line's end dragged from where it is).

### Leaders and symbols

Notes, balloons, datum labels, feature control frames, surface finish,
weld and edge break symbols and hole callouts are leaders: an arrow (a
triangle, a dot) on their pick, a line to their text, symbol or frame.

**The tip.** The arrow goes to the pick's point nearest where it was
clicked (`at`, view mm). `add_drawing_annotation` takes `picked_at`
(sheet mm): where its first pick was clicked, when its picks are the
model's picks rather than points (a pick given as a point already says
where it was clicked); it is kept as `at` for the leader kinds (note,
datum, frame, finish, balloon, hole callout, weld, edge break), so that on
a round face seen from the side (one pick drawn as two outlines either
side of its axis) the arrow goes to the outline on the click's side of
the axis; on a straight edge or a circle the arrow stays at the edge's
middle. The application's Surface Finish, Datum Label, Feature Control
Frame and Weld Symbol tools send their pick's click as `picked_at`; the
placing click stays `at` (where the label goes). `tip_along` keeps where
a datum label's triangle, a frame's arrow, a surface finish symbol's tip
and, once slid, a note's or a balloon's arrow sits along its pick: the
fraction of the way from the pick's start by its own direction, 0 to 1 (an
edge from its start to its end, an arc from its first end to its second,
seen tilted too, a round face along its axis, on the outline on the side
of `at`, a circle seen from the side across from its low end); set when the label is added,
its picks change or it is kept from the model, so the tip keeps its place
on the edge when the model or the view changes; left out on a point, a
whole circle seen end on or tilted, and labels of older files, whose tip is the
pick's point nearest `at`.

**Sliding the tip** (`edit_drawing_annotation`'s `slide`, `[dx, dy]`, a
drag on the sheet), for a datum label's triangle, a frame's arrow, a
surface finish symbol's tip, a weld symbol's arrow and a note's or a
balloon's arrow (any other annotation refuses it: `a … has no tip to slide
along its edge: a datum label's triangle, a feature control frame's arrow,
a surface finish symbol's tip, a weld symbol's arrow and a note's or a
balloon's arrow slide`): the tip moves to the pick's point nearest where
the drag takes it, clamped to the pick's ends (`at` and `tip_along` then
that point's), so it keeps its place along the edge when the model or the
view changes.

- A datum label's square, a frame, a finish symbol and a weld symbol's
  reference line keep their `text_offset` from the tip and follow it (a
  frame stays level, ISO 1101). On a straight edge they run on along the
  edge's line past its ends (`tip_along` below 0 or above 1) and then draw
  their own thin extension line from the drawing's extension gap off the
  edge's nearer end to 2 mm past the tip, as an `edge_extension` draws
  one; it stays an annotation of the edge, its pick unchanged, and keeps
  its fraction when the edge's length changes. A dimension's extension
  line runs on the edge's line, so a symbol slid there stands on it;
  nothing snaps to another annotation. A datum label on a face picked face
  on (`on_face`) slides over the face's plane.
- A note's shoulder and a balloon's circle stay where they are on the
  sheet: `text_offset` is set again from the new tip (from the default,
  10, 8 for a note and 12, 10 for a balloon, when it was left out). Their
  arrows stay on their edge (`tip_along` beyond 0 to 1 is refused for a
  note and a balloon). The picks stay, so a balloon, also one a parts list
  placed, keeps its body and occurrence and with them its row's number.
- One undo step each: `Move datum A of Drawing1` (a datum label moved is
  named by its letter), `Move note 3 of Drawing1`, `Move balloon 7 of
  Drawing1`, `Move surface finish symbol 3 of Drawing1`. A `move` moves
  the text, the circle or the symbol alone.
- A slide that cannot move the tip succeeds, changes nothing, adds no
  undo step, and its result carries a `warning`: `the arrow is on a point
  and cannot slide` for a point pick (which keeps its point), `the arrow
  cannot slide further along its edge` when the drag ends where the tip
  already is (a note's or a balloon's arrow at its edge's end, dragged on
  past it). The application shows it as the sheet's hint after the drag.

```json
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 7, "slide": [0, 5]}
→ {"drawing": "D1", "annotation": 7, "warning": "the arrow is on a point and cannot slide"}
```

**Datum labels.** `terminator`: `"triangle"` or `"dot"` (a filled dot, 1
mm radius, the leader from its middle), given on `add_drawing_annotation`
and `edit_drawing_annotation` (`null`: the default); left out, a dot on a
face picked face on and a triangle on anything else. Only a datum label
has one.

**Surface finish symbols** (ISO 1302). `finish` takes `process` (`any`,
`removal`, `no_removal`), `text` (the requirement, `Ra 1.6`), `rotation`
(degrees counter-clockwise from upright, a whole turn at most either way)
and `stand` (`"left"` or `"right"`: the side of its pick it stands on, by
the pick's own direction at the tip as its view shows it: an edge's from
its start to its end, a circle's counter-clockwise, a round face's outline
along its axis). Without `rotation`, a symbol with a `stand` rises square
to its pick at its tip on that side; with `rotation` it is turned so on
the sheet whatever its pick (and turns with its view when the view is
rotated); without either (a finish on a point, one of an older file) it
stands upright. Its requirement reads from the bottom or the right: where
it would read from the top or the left, the symbol is drawn mirrored, its
long leg on the other side. A new symbol on a view gets its `stand`
unless the command gives `rotation` or `stand`: the side its symbol was
placed to when `at` puts it off its tip, else the side where the view
shows no material 1 mm of paper from the tip (inside a section's cut
face, or inside a planar face the view sees face on), else, where both
sides or neither show material, the side away from the view's middle;
none on a pick that runs no way (a point). It is worked out again when the
symbol's `picks` change and when an edit leaves its `finish` with neither
`rotation` nor `stand`. **On the sheet**: `"type": "finish"` with no
`view` makes a symbol of the sheet (a general requirement, a legend's
symbol): `sheet` (0), `at` (its root, sheet mm), `finish` (`process`,
`text`, `rotation`; no `stand`), `height`; no picks, points, pen or
`text` (`a surface finish symbol has no text of its own: its requirement
is its finish's text`). It is kept as one of the sheet's `notes` with its
`finish` and no `text`; the `drawing` query lists it with `"type":
"finish"`, `"view": null`, its `finish` and its requirement as `label`;
its group is `surface-finish`, upright or turned by its rotation, no
leader. `edit_drawing_annotation` takes its `finish`, `at`, `move` and
`height` (anything else refused, and a `finish` for a text note);
`delete_drawing_annotation` deletes it. Undo steps `Add surface finish
symbol 4 to Drawing1`, `Move surface finish symbol 4 of Drawing1`, `Edit
surface finish symbol 4 of Drawing1`. The application: Surface Finish
clicked on the sheet away from every view adds the sheet's symbol there;
its panel's Rotation (°) row (empty: Auto) sends `finish` with `rotation`;
a drag that starts on a finish symbol's root (its leader's arrow once it
has one) or on a weld symbol's arrow slides the tip.

Code: `slid`, `kept_label`, `keep_label`, `keep_tip_along` (`annotate.rs`),
`AddAnnotationCommand::picked_at`, `ViewAt::true_distance`
(`drawing_annotations.rs`), `withPickedAt` (`app/drawings/DrawingTools.cpp`),
`DrawingWorkspace::annotationTipMoved`. Tests: `core/model-drawing/src/annotate.rs`
(`a_notes_and_a_balloons_arrow_slides_along_its_edge_and_its_label_stays`,
`a_datums_tip_keeps_its_place_along_its_edge_and_slides_along_it`, a
frame left, right, above and below its arrow),
`core/model-drawing/src/annotate_finish_tests.rs` (a
finish standing square on both sides of an upright edge
and mirrored under a level one; Rotation 30 and its turn with the view; an
older file's finish upright; the side by the material, by the view's
middle and by its placed symbol; a frame's and a weld symbol's arrow run
on, the frame level),
`core/model-tests/drawing-views/src/drawing_annotation_tests.rs`
(`datums_on_an_edges_extension_and_on_a_face_keep_their_place`),
`core/model-tests/drawing-views/src/pick_tests.rs`
(`a_finish_stays_on_the_outline_clicked_after_the_bores_diameter_changes`),
`core/model-tests/drawing-views/src/finish_symbol_tests.rs`,
`app/tests/drawing_finish_tools.cpp`, the app unit test
`drawingPickedAtToolsTests`.

### Hole callouts on drawing views

A drawing annotation of the type `hole_callout` writes a hole's size
information on a leader note, picked on the view instead of a hole table:

- **Its pick** is one circle seen end on, or a round face seen from the
  side, of a hole, picked as a centre mark's is (`drawing_pick` with
  `"type": "hole_callout"` wants a circle or a round face). `at` is where
  its text goes; it is drawn as a note is, the text on a shoulder at the
  end of a leader with an arrow, in the drawing's letters (`height`: its
  own).
- **Its arrow**: on a circle seen end on its text is kept from the hole's
  centre, as a diameter dimension's is (`text_offset`: the shoulder from
  the centre, paper mm; stored with `"text_from_center": true`), and the
  arrow lands where the line from the shoulder to the centre crosses the
  circle, so the leader always points at the centre: placed left of the
  hole the arrow is on its left, and a drag of the text (`shift`) takes the
  arrow round the hole; the 45° snap of a leader's drag (`drawing_snap`)
  turns it about the centre. Without `at` its text goes up and right of
  the circle's right side. On a round face seen from the side the arrow
  stays at the pick's point nearest where it was clicked, its text kept
  from it. A callout of an older file (no `text_from_center`) keeps its
  text where it was drawn: its `text_offset` (from where its arrow was) is
  read so when it is drawn, its arrow then pointing at the centre, and
  stored from the centre at its next move. `edit_drawing_annotation`'s
  `text_offset` is from the centre.
- **Its lines** are the model's hole callout's ([Hole callouts and the
  reference look](#hole-callouts-and-the-reference-look)), worked out
  whenever the sheet is drawn, so that they follow the hole's size, depth
  and thread: the count of the feature's holes with the copies patterns
  and mirrors made of them on that body (`4x`), the thread of a tapped
  hole or `Ø` and the drill, `THRU` or `↧` and the depth, then the
  counterbore (`⌴ Ø11 ↧ 6.8`) or countersink (`⌵ Ø12 × 90°`), on a
  pattern's copy of another size the copy's own; a round face
  of a thread feature its thread; on a circle that is no hole feature's,
  the circle's `Ø`. In the sheet's length unit. Under ASME:
  [ASME layout](#asme-layout).
- **Its pitch circle**: `pitch_circle` (`true` or `false`,
  in `add_drawing_annotation` and `edit_drawing_annotation`; off when left
  out) adds a line after the hole's with the diameter of the circle
  through the centers of the holes counted, `@ Ø190 PCD`, under ASME
  `Ø190 B.C.`, in the sheet's length unit. `angular_spacing` writes on
  that line, or alone, how they are spaced: `EQSP` evenly all the way
  round, else the angle between neighbors evenly spaced on a part of the
  circle (`@ Ø190 PCD 30°`). Both are worked out on every draw from the
  holes' axes on the body, so the diameter is twice the pattern's radius
  whatever it is changed to. Three or more holes with parallel axes lie on
  a circle when each center is within 0.01 mm of it, as a
  `center_pattern`'s; where they are on none (or not evenly spaced) the
  line is left out and the entry has a `warning`. A hole's axis is read
  from its round faces: its wall or, where a modeled thread took all of it
  (one with a radial clearance), the thread's crests and roots, on copies
  and on a moved body too. Holes with no round face left (a
  [thread](holes-machine-elements.md#thread) feature with `rounded` crests
  and roots, right through) are counted, but have no circle.
  Refused on another type of annotation.
- **Its own texts** are `format`'s `before`, `after` and `replace`, as a
  dimension's (no `decimals`, `prefix` or `tolerance`, no `text`:
  refused). `before` goes in front of the first line and `after` after the
  last, a space between; a line break in either makes a line of its own
  (the lines of `before` but its last stand above the first line, the
  lines of `after` but its first below the last). A line break at the end
  of `before` puts all its lines above the first line (`"TYP\n"`: `TYP` on
  a line of its own), one at the start of `after` all its lines below the
  last (`"\n2 PLACES"`); `edit_drawing_annotation` keeps such a line
  break, the spaces around it and further empty lines trimmed, and the
  sheet trims each line's spaces and drops empty lines. They are kept
  while the hole's lines change. `replace` puts the drawing's own text
  (its lines split at line breaks) in place of the hole's lines, `before`
  and `after` kept, so that its own words do not follow the hole while
  set; an empty one (`null`) is the hole's lines again.
- **Placeholders in `replace`** do follow it: each is filled
  from the model on every draw, the text around them and its line breaks
  kept as typed (in either case, `<PCD>` as `<pcd>`).

  | Placeholder | Filled with |
  |---|---|
  | `<quantity>` | the count, `1` for one hole |
  | `<hole_specification>` | the hole's lines without the count, `Ø17 THRU`; a counterbore's, a countersink's or a drill's second line with its line break |
  | `<pcd>` | the pitch circle's diameter, `Ø190` |
  | `<angle>` | the angle between neighbors evenly spaced on it, all the way round too, `60°` |

  `"<quantity> Nos × <hole_specification>\n@ <pcd> PCD"` writes `4 Nos ×
  Ø17 THRU` over `@ Ø190 PCD`. A name between `<` and `>` (letters, digits
  and underscores, a letter first) that is none of these is written as
  typed, and so are `<pcd>` and `<angle>` where the holes are on no circle
  or not evenly spaced.
- **The `drawing` query** gives its entry the hole's lines as they are,
  `lines` (the pitch circle's with them while it is on), and on one line
  each (split at `\n`) `measured`, what `replace` takes the place of (the
  panel's placeholder and Measured row); `label` is what the sheet writes,
  its lines joined by ` / `; `quantity` the count; `hole_circle` the circle
  the holes lie on, `null` for none, else `{"diameter": 190, "angle": 60,
  "full": true}` (mm; degrees between neighbors, `null` when uneven;
  `full` when they go all the way round); `unknown_placeholders` and
  `missing_placeholders` those of `replace` left as typed, the ones MitCad
  does not know and the ones the holes have no value for, each left out
  when there are none (with the latter a `warning`).
- **Refused** when its pick gives no hole or circle (`a hole callout
  points at a hole: a circle seen end on, or a round face seen from the
  side`); one whose hole is gone is broken as the other annotations are.
- One undo step each: `Add hole callout 3 to Drawing1`, `Edit hole
  callout 3 of Drawing1`, `Move hole callout 3 of Drawing1`. Kept in the
  design file with its pick and `format`; drawn into the PDF, SVG, DXF and
  DWG exports and prints as the sheet draws it (its group `hole-callout`).
  `keep_drawing_model_items` keeps a model hole callout as a drawing
  `hole_callout` on the same pick.

The application (`app/COMMANDS.md`, *Drawings*): the Drawing tab's
**Hole Callout** (`drawing.hole_callout`) in the Text group after Note;
its panel's Pitch Circle, Angular Spacing, Text Before, Text After,
Replace Value and Text Height.

Code: `AnnotationType::HoleCallout` and its checks (`annotate_def.rs`),
its layout and `hole_callout_text` (`annotate.rs`), the circle and the
placeholders (`hole_words.rs`), `hole_words_of`, `WrittenCallout`, the
`drawing` query's entry, the keep (`drawing_annotations.rs`), the holes
counted (`holes_on`, `holes_alike`, `hole_callouts.rs`). Tests:
`core/model-drawing/src/hole_words.rs` (the circle and the spacing of odd
and even counts, of a part of a circle, holes on none, templates),
`tools/cli/drawing-hole-pattern-callout-test.py` (a Circular Pattern on the
real kernel: its quantity and radius, the hole's diameter and thread
changed, saved, opened again, exported; holes with a modeled thread,
without and with a radial clearance, their body moved and
mirrored), `core/model-drawing/src/annotate.rs`
(`hole_callout_tests`: the exact lines of a simple, a counterbored, a
countersunk and a tapped hole with texts before, after and in place of
them, line breaks at their inner ends), `core/model-drawing/src/annotate_callout_tests.rs`
(the arrow on the line to the centre placed left of, above and right of a
hole, dragged round it, snapped, a callout of an older file, a round face
seen from the side; the ASME shoulder and lines on either side of a hole
seen end on and ISO's for the same placement, a drag across the hole, a
wall seen from the side), `core/model-api/src/annotations.rs` (a format
edit keeping the line break),
`core/model-tests/drawing-views/src/hole_callout_tests.rs` (a counterbored
hole's lines following its diameter and depth, own texts kept, replace and
back, a tapped hole, a round face of no hole, a refused pick, the file,
undo, a kept model callout, a pattern's copies and their circle),
`core/model-tests/drawing/src/hole_callout_export_tests.rs` (PDF, SVG, DXF
and DWG, a filled template too), `app/tests/drawing_tools.cpp` and the UI test
`tools/ui-scripts/drawing-hole-callout.mitcad-ui` (Linux, Windows, macOS).

### Centre marks, centrelines and extensions

- **`center_mark`**: crossed centre lines beyond the rim of a circle seen
  end on, or the centreline of a round face seen from the side.
- **`centerline`**: a round face's axis; the line through the centres of
  two circles or points, also of circles seen tilted (ellipses), 2.5 mm on
  past each centre; the line halfway between two parallel edges, over
  both. Of two concentric arcs seen end on (a curved slot's sides; or an
  arc and a whole circle about the same centre) it is the arc halfway
  between them, through the centres of the slot's ends, from one end's
  centre to the other's and run on beyond each by the ends' radius and 2.5
  mm, long-dash dotted (the sides' ranges of angles taken together). Two
  concentric whole circles are refused (`the picks share their center`).
- **`center_pattern`** (one circle seen end on, or several): the circles
  of the pattern, found from one: those of its body (where the same
  occurrence places it) the view sees end on, as large and picked as it was
  (edges or round faces), where it shows them, each centre once, the one
  picked first (up to 256); kept by name, so the pattern follows the
  model. About one centre: the circle through their centres (long-dash
  dotted; an arc over them, a little beyond the outer ones, when a gap
  between two of them is wider than one and a half of their pitch), a
  radial line through each and a small cross at the centre; in a row: the
  line through them beyond the outer ones and a cross line on each; else a
  centre mark on each. Group `center-mark`. It draws radial lines through
  its circles, not their centre marks.
- **`edge_extension`** (two straight edges, or one): two: thin lines from
  each edge's nearer end, the drawing's extension gap off it, to 2 mm past
  where their lines meet (none where the corner lies on the edge); refused
  for parallel edges. One: thin lines beyond both its ends by
  `line_offset` (paper mm, 10 when left out). Group `edge-extension`.

A centre pattern and an edge extension are refused when they cannot be
drawn when added (a straight edge for a pattern, parallel edges), and
broken when their picks are gone or no longer draw them. Undo steps `Add
centre pattern 7 to Drawing1`, `Add edge extension 8 to Drawing1`.
`drawing_pick`'s `type` picks circles for the first, straight edges for
the second.

**Ends and pattern of one's own.** A `center_mark` or `centerline` added
by hand takes a reach and a pattern of its own: `edit_drawing_annotation`'s
`reach`, an object of signed paper mm, each end given changing and the
others staying: a line's or an arc's `start` and `end` (a centreline's
first and second end by its picks, between parallel edges along the first
edge's direction; a curved slot's arc its counter-clockwise start and its
end, along the arc; a round face's axis seen from the side from its
start), a cross's `left`, `right`, `top` and `bottom` arms on the sheet's
axes it draws them along. Positive runs the end on beyond where it ends by
default (the circle's rim or the line's last pick and 2.5 mm), negative
stops it short, 0 is the default end. `linked` (Link Ends, off by
default) is stored with them: an end given while it is on moves the
opposite end on its axis (start with end, left with right, top with
bottom) by as much, unless that one is given too. `reach: null` sets every
end back to 0 and Link Ends off. `pattern` sets its pattern
(`continuous`, `dashed`, `chain`, `phantom`, narrow); `null` is Auto, the
drawing's `center_pattern`, else long dash dotted (a small circle's cross
continuous). They are stored as the annotation's `reach` (its non-zero
ends and `linked`) and `pattern`, left out when unset; the `drawing`
query's annotation entries list them. An edit of the ends lays the
annotation out on its picks first and is refused in words where an arm
would end at or behind its centre (`a center mark's arm is shortened past
its center`), a line's ends would meet or pass one another, or an arc's
would (`… past its other end`); every end moves at most 500 mm either way.
A reach or a pattern on another annotation, a pattern of Auto or a reach
on a line or an arc drawn in a view, is refused in words. The undo step is
`Edit <kind> <id> of <drawing>`. The drawing's `center_reach` is added to
every end of the centre marks and centrelines added by hand
([Drawing center line ends, section letters and Drawing
settings](drawing-views.md#drawing-settings)).
The pattern and the colour combine; the SVG, the PDF, the DXF and the DWG
draw the pen the group carries.

**Dashes fitted to their length.** With a patterned pen (`chain` by
default, or the `hidden` or `phantom` pen of its own `pattern` or the
drawing's `center_pattern`) each of a centre mark's two lines (a view's
automatic marks, a `center_mark` annotation, the marks of a
`center_pattern`) is drawn piece by piece from end to end: a short dash of
2 mm (a third of the pen's long dash where that is shorter) about the
centre, so that the two lines cross on it, the pen's gaps and dots on each
side, and on each side as many long dashes of one length as fit, none
longer than the pen's long dash, the last ending at the arm's tip; a side
too short for that runs the centre dash on to its tip. A `center_pattern`'s
radial and cross lines through each circle are drawn the same way. A
`centerline` annotation, a `center_mark` on a round face seen from the
side and a `center_pattern`'s line through a row are one fitted chain from
end to end, as a view's automatic centrelines are; a `phantom` one shows
both its dots, a `hidden` one its gaps. Each piece is a `line` item no
longer than its pen's first dash, so the sheet, printing and the PDF, SVG
and DXF/DWG files draw the same dashes. A continuous pen (a circle under 8
mm across on the paper in Auto, or the `continuous` pattern) draws four
arms from the centre, a centreline as one line. What refers to a mark
takes each arm whole, from the centre to its tip as far as its reach runs
it, over its gaps and dots.

Code: `CenterReach`, `ViewAnnotation::reach`, `pattern`,
`with_drawing_defaults` (`annotate_def.rs`), `center_mark_reaching`,
`centerline_reaching`, `slot_arc_ends`, `centerline_ends_reaching`,
`center_mark_arms` (`annotate.rs`), `ReachEdit`, `resolve_drawn`
(`drawing_annotations.rs`). Tests: those in `core/model-drawing/src/annotate.rs`
(a centre pattern on a bolt circle, an arc of one, a row and scattered
holes; edge extensions to a corner and of one edge; the slot's centre
arc), `core/model-drawing/src/center_reach_tests.rs`,
`core/model-tests/drawing/src/center_reach_tests.rs` (one end alone and
linked, a cross's arms, refusals, pattern and colour, undo, redo, save and
reopen, the SVG, a dimension and a click on the edited lines, the
drawing's settings), `core/model-tests/drawing-views/src/feature_tests.rs`
(a centre pattern from one hole by name and by a click, broken when a
hole goes; edge extensions), `tools/ui-drawing-features-test.sh`.

### Lines, arcs, texts, rectangles and hatches

Drawn outside the model, on the sheet or in a view.

- **`line`** (`points`: its two ends), **`arc`** (`points`: its centre,
  its start and its end, counter-clockwise from the start; an end the way
  the start lies makes a whole circle) and **`text`** (`at`, `text`,
  `height`), each with a `view` or, instead, a `sheet` (0): points are
  sheet millimetres. On the sheet they are kept in sheet millimetres (a
  text on the sheet is a text note); in a view in its coordinates (model
  millimetres in the view's plane), so that they move, scale and turn with
  the view. Their ids are the drawing's annotation ids. Undo steps `Add
  line 4 to Drawing1`, `Move arc 5 of Drawing1`, `Edit text 6 of
  Drawing1`; `delete_drawing_annotation` deletes them, and a view's
  deletion takes its own along. Refused: other annotations' fields on
  them, a line of no length, an arc of no size or turning backwards, a
  text without its text or place, a pen for a text, `points` or `pen` for
  other annotations (`… no points or pen`), a text in a sheet's `sketch`
  in a file.
- **The pen** of a line or an arc: a `width` (`thin` (default, 0.18 mm),
  `thick` (0.35 mm), `extra_thick` (0.7 mm, ISO 128's extra wide line))
  and a `pattern` (`continuous` (default), `dashed` (3 mm dashes, 1 mm
  gaps), `chain` (long dash dotted, 12, 1.5, 0.5, 1.5 mm), `phantom` (long
  dash double dotted, ISO 128 type 05: 12, 1.5, 0.5, 1.5, 0.5, 1.5 mm)),
  any width with any pattern; the dashes are the same at every width.
  Both are taken when added and edited (an edit changes the one given and
  keeps the other), and so is `pen`: `thin`, `thick` and `extra_thick`
  are that width and continuous, `hidden` thin and dashed, `chain` thin
  and chain; given with `width` or `pattern`, `pen` sets both first and
  those change their part. An unknown width or pattern is refused. The
  sheet draws a combination with its width's line width and its pattern's
  dashes (the `drawing` query's pens `thin`, `thick`, `extra_thick`,
  `hidden`, `chain`, `dashed_thick`, `dashed_extra_thick`, `chain_thick`,
  `chain_extra_thick`, `phantom`, `phantom_thick`, `phantom_extra_thick`),
  and so do the PDF and SVG files; DXF and DWG put each combination on a
  layer of its own (`HIDDEN_THICK`, `HIDDEN_EXTRA_THICK`,
  `SECTION_LINE_THICK`, `SECTION_LINE_EXTRA_THICK`, `PHANTOM`,
  `PHANTOM_THICK`, `PHANTOM_EXTRA_THICK`; `export_drawing`'s layers). A
  pen one of the five names says exactly is written as `pen` (left out when
  thin and continuous); the other combinations as `width` and `pattern`.
- **References in a view** (`refs`): a line or an arc with a `view` may
  refer to the points of the model its clicks snapped to, one per point
  of `points` (a line's two ends; an arc's centre, start and end), each
  the `pick` a `drawing_pick` with `"want": "snap"` answered for that
  click (an edge's end, a straight edge's middle, a circle's or an arc's
  centre: a pick with `point`, an extreme point, a quadrant, a point along
  a centre line) or `null` where the click snapped to nothing (a pick
  alone does not find a centre line's foot again). Each given pick is
  checked on the view: refused when it is a whole edge or face (`its
  second end refers to a point of the model: …`), when the view does not
  show it, or when the point is not where it lies (an arc's end: not in
  its direction from the centre). The points are kept as drawn. On every
  draw each reference is found again on its view (as an annotation's pick)
  and the item drawn there: a line's ends; an arc about its centre, its
  radius from its start point, its start and end angles from its start
  and end points (`end` gives the direction only). Points without a
  reference keep their view coordinates. A reference that is not found
  (its edge gone, or not seen by the view any more), or references that
  fall together, leave the item drawn at its stored points, its entry
  `broken: true` with `error` and a warning notice in words (`the point its
  second end refers to is no longer in the view; it is drawn where it was
  placed`), and a line of the sheet's `warnings` (`line 4 on view 1: …`).
  A reference may be an end of another line drawn in the view (`"drawn":
  {"kind": "view_line", "line": 9}` with `"point": "start"` or `"end"`):
  the item follows that line. One that leads back to its own item, its own
  line's end or through other lines' references, is refused, nothing
  changed (`its second end would refer back to itself, directly or through
  other lines: refer it to a point of the model`); a file that holds one
  opens, and each line of the loop is drawn at its stored points, broken
  (`its second end refers back to itself, directly or through other lines;
  it is drawn where it was placed`). A line outside the loop that refers to
  one in it follows it where that is drawn.
  Edits keep the references when the pen changes; an item that refers is
  edited where it is drawn: given new `points`, a point left where it was
  keeps its reference and a point moved drops its own, unless `refs` comes
  with the `points` (then those, checked as when added; the application's
  end handles send the dragged point's snap, or `null`, and the others'
  references as kept, in one undo step); a `move` (a drag of the whole
  item) drops them all. `refs` alone, on the sheet, or on a text or a
  hatch is refused. Paths and names of the references follow the design
  as annotations' picks do. Files: a line's `from_ref` and `to_ref`, an
  arc's `center_ref`, `start_ref` and `end_ref`, each left out when none.
- **A point along a centre line** (`along`, view mm from the line's start
  as the view sees it, negative before it): beside the line's pick whole
  (a round face seen from the side: `face`, no `edge`, its axis; a centre
  mark's line or a centre pattern's radial line, `"drawn": {"kind":
  "center_mark", "arm": "up"}`, `pattern_line`; a centreline annotation's
  line, `"drawn": {"kind": "centerline", "centerline": 4}`), with no
  `point`, `on_face`, `on_cut`, `side`, `outline`, `extreme`, `bend` or
  `crossing` (`a point along a center line is picked by the line alone:
  …`). It is found again on every draw from the line. Only a drawn
  item's references take it (`a point along a center line is what a line
  drawn in the view refers to, not a pick of an annotation`).

  ```json
  {"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
   "points": [[170, 170], [170, 190]], "pattern": "chain",
   "refs": [{"body": "F2.b0", "face": "F2:side(c3[c2,c4])", "along": 18},
            {"body": "F2.b0", "face": "F2:side(c3[c2,c4])", "along": 38}]}
  ```

- **A circle** is a whole arc: `"type": "arc"` with `points` [centre, a
  point on it, the same point again], its pen and `view` or `sheet`. In a
  view its `refs` give the centre's pick and the point's pick twice (start
  and end), or `null`; each follows the design as an arc's does, so a
  circle about a pattern's centre through one hole's centre follows the
  holes. The `drawing` query's entry of a whole arc has `"circle": true`
  (the application names it Circle). Edited with new `points`, a whole arc
  stays whole: it ends where it starts, wherever its given end lies. A
  broken reference of its point says "its point on the circle".
- **A rectangle**: `"type": "rectangle"` with `points` (two opposite
  corners on the sheet), the pen (`pen`, `width`, `pattern`) and `view` or
  `sheet`: four `line`s, ids from the next free on, around from the first
  corner (to the second's x, to the second, to the first's x, back to the
  first), its sides along the sheet's axes (in a turned view too: each
  corner is taken into the view's coordinates), each with the pen, in one
  undo step `Add rectangle <first id> to <drawing>`; the answer has
  `annotation` (the first line's id) and `annotations` (the four). In a
  view `refs` gives one pick or `null` per corner; a corner's pick goes to
  the two lines that meet there (the first line's `from_ref` and the
  last's `to_ref`; the second's `to_ref` and the third's `from_ref`),
  checked as a line's. Refused: corners on one line across or up the
  sheet (`a rectangle has a width and a height`), other than two points,
  `refs` other than two, `refs` on the sheet, and `at`, `text`, `height`,
  `angle` or `spacing`. Each line is then a line as any other.
- **A hatch** (`"type": "hatch"`) with a `view`, `at` (a sheet point
  inside the area), `angle` (45 (default) or 135 degrees) and `spacing`
  (paper mm, 0.5 to 20; default 2.5, section hatching's plain one): the
  area of the view around `at` that its visible edges (lines, arcs and
  circles as they are, polylines as lines, B-splines as themselves) and
  its own lines and arcs as drawn close, found with the sketches' region
  finder (`mitcad_model::sketch::regions`): the area the point lies in,
  its holes left out. The point is kept in the view's coordinates and the
  area found again on every draw, so it follows the design. Drawn by
  `hatching::draw` on the hatch pen in its group (`sketch`, `A<id>`), so
  it is in the sheet and in every export and print as section hatching is
  (DXF and DWG on the `HATCH` layer). Where no area closes around the
  point it is `broken: true` with `no closed area lies around its point:
  …` and listed beside the view. `edit_drawing_annotation` takes `angle`,
  `spacing`, `at` and `move`. Refused: on the sheet (`a hatch is drawn in
  a view`), `points`, a pen, a text or a height, a spacing out of range,
  `angle` or `spacing` on anything else. File: `{"type": "hatch", "id": 7,
  "at": [x, y], "angle": 45, "spacing": 2.5}` in a view's `sketch`.

The `drawing` query lists them among the sheet's `annotations` in their
file form (`type`, `id`, `from` and `to`; `center`, `radius`, `start`,
`end` in radians; `text`, `at`, `height`; `pen`, `width`, `pattern`;
their references) with `view` (null on the sheet), `label` (a text's
lines joined by ` / `, else `line`, `arc` or `hatch`) and `box`; a view
lists their ids under `sketch`. Group: `sketch` (`A<id>`). Files: a
sheet's and a view's `sketch`, left out when empty (a sheet's holds no
hatch). A line or an arc a local section's boundary runs along cannot be
deleted while the local section is there ([Linked sketched local-section
boundaries](drawing-views.md#linked-sketched-boundaries)).
A text note's, a text's and a leader note's `{param:Name}` and property
names are filled in when drawn ([Parameters in drawings'
texts](parameters.md#parameters-in-drawings-texts),
[Properties in drawings' notes and
texts](parameters.md#properties-in-drawings-notes-and-texts)).

**The application.** Line drawn In the View Clicked turns its second end
onto 0°, 45°, 90° and their multiples from its first within 4°, or along
the last straight edge the pointer passed over (a `drawing_pick` with
`"want": "line"` while no point is near) or square to it, the angle beside
the pointer (logged `Drawing point 2 at X,Y (at 90 degrees)`); a point
snap and Snap to Grid win over the angle, Shift (Alt where the desktop
leaves it) places it as clicked. A selected or hovered drawn line or arc
is marked along its own path (`Drawing annotation 3 marked along its path,
handles at …`); selected alone, a drag on an end handle moves that end
alone, snapping as Line's clicks do, logged `Drawing annotation 3 end 1
dragged to …`. See app/COMMANDS.md.

Code: `SketchItem`'s `refs`, `Hatch`, `through`, `arc_through`,
`ViewPick::along`, `check_along` (`annotate_def.rs`),
`core/model-api/src/drawing_view_sketch.rs` (`followed`,
`bounding_curves`, `hatch_area`, `point_words`, `leads_to`,
`leads_back`), `add_sketch_item`,
`add_sketch_rectangle`, `edit_sketch_item`, `sketch_entry`,
`checked_refs`, `check_ref_loops`, `drawn_followed`, `point_along`, `line_of`,
`distance_along` (`drawing_annotations.rs`), `lay_out_hatch`
(`annotate.rs`), `app/drawings/DrawingSheetView.cpp` (`lineEnd`,
`sketchEndAt`, `sketchEndTarget`, `sketchPoints`),
`app/drawings/DrawingTools.cpp` (`snapLineAngleAlong`),
`app/drawings/DrawingWorkspace.cpp` (`snapPoint`, `sketchEndDragged`,
`hoverEdgeDirection`). Tests: `core/model-tests/drawing/src/view_sketch_follow_tests.rs`
(a plate's top view: a line from a corner to an edge's middle and an arc
about the hole's centre after the length and the hole's place change, the
edge gone; a hatch in the outline without its hole, in an area two drawn lines close,
where none closes, in the SVG and DXF files; a line on another line's end
following it, references that lead back to their own line refused, and a
file that holds them),
`core/model-api/src/drawing_view_sketch.rs` (unit tests),
`core/model-tests/drawing-views/src/feature_tests.rs` (lines, arcs and
texts on a sheet and in a view moving and scaling with it, edited, saved,
refused and deleted), `core/model-tests/drawing-views/src/view_line_axis_5003_tests.rs`
(a line between two snaps on a bore's axis kept, saved and following the
part made longer with the bore moved sideways; a linear dimension between
the line's ends by clicks, an aligned one, Auto on the line alone, broken
in words when the line is deleted), `line_style_tests.rs`.

### Colours, letters and hidden annotations

**Colour.** Every annotation on a view takes a colour of its own
(`AnnotationType::takes_color`): a dimension (`linear`, `angle`,
`radius`, `diameter`, `ordinate`), `hole_callout`, `center_mark`,
`centerline` and `center_pattern`, a leader `note`, the symbols (`datum`, `frame`, `finish`,
`weld`, `edge_break`), a `balloon`, an `edge_extension` and the tables
(`hole_table`, `parts_list`, `bend_table`); so does a text, a surface
finish symbol and a custom table on the sheet (stored as the note's
`color`). An annotation of what is drawn on the sheet takes one too.
`edit_drawing_annotation`'s `color`, one of `red`, `yellow`, `green`,
`cyan`, `blue`, `magenta`, `gray`; `null` sets it back to Auto (the
sheet's ink). It is stored as the annotation's `color` (left out for Auto)
and listed in the `drawing` query's annotation entries, each of which says
whether it takes one (`takes_color`) and a text colour
(`takes_text_color`), what the Drawing panel shows its rows by. A line,
an arc, a hatch or a text drawn in a view or on the sheet keeps its pen in
the sheet's ink and is refused a colour (`only an annotation, a text on
the sheet, a symbol or a table has a color of its own: …`). A table's
colour is its grid's and its texts'; a balloon's its circle's, leader's
and number's; a symbol's its lines', leader's and texts'.

**New dimensions' colour.** `add_drawing_annotation` takes `color` too
(`null` for Auto; what keeps the sheet's ink is refused one). Left out, a
dimension (`linear`, `angle`, `radius`, `diameter`, `ordinate`, whatever
its picks choose for `dimension`, each of a `series`, and one of what is
drawn on the sheet) is stored with the drawing's `dimension_color` (New
Dimension Color, [Drawing settings](drawing-views.md#drawing-settings)),
and so is a dimension of the model that `keep_drawing_model_items` makes
the drawing's own; its `text_color` stays Same as Color, so its text,
lines, extension lines and arrows are all in it. Every other annotation
stays Auto, a hole callout too. It is read when the dimension is added
only: a later change of the setting changes no dimension there, a copy
keeps the colour of what it copies, and `edit_drawing_annotation` changes
it as any other. Code: `DrawingDefaults::new_annotation_color`
(`core/model/src/drawing/def.rs`), `AddAnnotationCommand::color_of`
(`drawing_annotations.rs`). Tests:
`core/model-tests/drawing/src/dimension_color_6704_tests.rs`.

**Text colour.** What takes a colour and writes a text
(`AnnotationType::takes_text_color`: all but a centre mark, a centreline,
a centre pattern and an edge extension, which are refused one in words:
`a center mark, a centerline or an edge extension writes no text: …`; a
text, a finish symbol and a table on the sheet take one) has its texts'
colour apart from its lines: `edit_drawing_annotation`'s `text_color`,
`auto` (the sheet's ink) or one of the colours above; `null` sets it back
to Same as Color, its texts in its `color`. Stored as `text_color`, left
out for Same as Color, so files saved before read and write the same.
`color` then paints the lines, extension lines, leaders, arrows and a
table's grid, and the texts too while `text_color` is left out: `"color":
"red", "text_color": "auto"` is a dimension or a note with red lines and
arrows and a black text; a table's `text_color` is its cells' texts'.
A colour or a text colour alone (or with `hidden`)
changes nothing else and is one undo step, `Color <kind> <id> of
<drawing>` (a text on the sheet `Color note <id> of <drawing>`, a custom
table `Color table <id> of <drawing>`), without working the view out, so
a broken annotation takes one too; several annotations are coloured or
reset as one step by running one edit each and `merge_undo` (the Drawing
panel's multiple selection, `Set the color of …` and `Set the text color
of the selected annotations of <drawing>`).
The model's annotations a view brings in and the centre marks and
centrelines a view draws by itself are always in Auto. The annotation's
group on the sheet carries it: the `drawing` query's group has `color`
(`#rrggbb`) when it has one and `text_color` (`#rrggbb`, `#000000` for
Auto) when its texts' ink differs from it, the drag preview's group too,
and the query
(with its geometry) lists the palette as `annotation_colors`: `[{"color":
"red", "rgb": "#ff0000", "index": 1}, …]` in the panel's order, `rgb` the
true colour of the standard colour `index` (1 to 6, gray 8). Every writer
starts from that group (`mitcad_model_drawing::sheet::Group::color` for
its lines and arrows, `Group::text_color` for its texts, set by
`Group::paint`): the
SVG writes its lines' `stroke` and its arrows' `fill` in the colour and
its texts' `fill` in the text colour (Auto writes black lines and texts
without a `fill`); the
PDF sets the stroke and fill colour (`RG`, `rg`) before the group and
black again after it, and a text of another ink in a state of its own
(`q … rg … Q`); the DXF puts its lines and arrow outlines on
layers of their own, `<category>_<COLOR>_<pen's layer>`, and its texts on
`<category>_<TEXT COLOR>_TEXT` (on `TEXT` when the text colour is Auto),
with the category from the group's class
(`DIMENSION`, `HOLE_CALLOUT`, `CENTER_MARK` for centre marks, centrelines
and centre patterns; `NOTE` for a leader note and a text, `DATUM`,
`FEATURE_CONTROL_FRAME`, `SURFACE_FINISH`, `WELD_SYMBOL`,
`EDGE_BREAK_SYMBOL`, `BALLOON`, `EDGE_EXTENSION`, `HOLE_TABLE`,
`PARTS_LIST`, `BEND_TABLE`, `CUSTOM_TABLE`), e.g. `DIMENSION_RED_THIN`,
`CENTER_MARK_BLUE_SECTION_LINE`, `HOLE_CALLOUT_GREEN_TEXT`, each layer of
the colour's index and the pen's line type and line weight, the entities
by layer; the DWG writes that drawing, its entities' colours by layer. An
annotation in Auto stays on the pens' layers and `TEXT`. Code:
`AnnotationColor`, `TextColor`, `ViewAnnotation::color`,
`ViewAnnotation::text_color`, `SheetNote::color` (`annotate_def.rs`),
`paint`, `lay_out`, `lay_out_note` (`annotate.rs`), `svg.rs`, `pdf.rs`,
`dxf.rs` (`annotation_layer`), `group_json`, `annotation_colors_json`
(`drawings.rs`), `color_rows` (`drawing_annotations.rs`). Tests:
`core/model-drawing/src/annotation_color_tests.rs` (the groups and the
four writers, the DWG read back, the new kinds and the text colour),
`core/model-tests/drawing/src/annotation_color_tests.rs` (two dimensions
in two colours, a multiple selection set and reset in one step, save and
reopen, a model and a view change, the exported files read back; a
leader note, a text, the symbols, a balloon and each table kind coloured
and set back, red lines with a black text in every writer). The
panel: [app/COMMANDS.md](../../../../app/COMMANDS-3.md#drawing-annotation-colors-mitcad3188).

**Letters and decimals.** Every annotation takes `height` (paper mm;
`null`: the drawing's again): its letters (dimensions, leaders, datum
labels, frames, finish symbols, balloons, tables, whose cells and rows
grow with them) are its own `height`, else the drawing's `text_height`,
else 3.5 mm; a text note's and a text's likewise. A dimension's value
takes its `format`'s `decimals`, else the drawing's `decimals`, else as
many as it needs, up to three ([Drawing defaults, sketches, patterns and
turned views](drawing-views.md#drawing-settings)).
File: an annotation's `height`, left out when none.

**Hidden annotations.** `edit_drawing_annotation` with `"hidden": true`
hides an annotation on a view (dimensions, centre marks, notes, symbols,
tables, balloons), `false` shows it again. Alone, the undo step is `Hide
dimension 4 of Drawing1`, `Show note 5 of Drawing1`; with other fields it
is the edit's. Hiding or showing recomputes nothing, and an annotation is
hidden without its view being worked out (so one whose view cannot be
drawn hides too). A text note on the sheet and a line, an arc or a text
drawn on the sheet or in a view are not hidden (`a text note has a text,
a place and a height only`, `only an annotation on a view is hidden or
shown again`). Nothing is removed: the annotation keeps its picks and
places; the file writes `"hidden": true` (left out when shown). An
annotation not drawn (its own `hidden`, or its view hidden) is listed
among the sheet's `annotations` with `shown: false` (`hidden`: its own
flag), `broken` false and no `box` or `label`, and is not laid out (no
warning about it); a drawn one has `shown: true`, `hidden: false`. The
export and File › Print draw the sheet as the query does, so they leave
hidden items out ([Hidden views and annotations, and the sheets'
contents](drawing-views.md#hidden-views)).

## Edge break symbols on drawing views

A drawing annotation of the type `edge_break` on a view: the requirement
on an edge of undefined shape (an external edge's burr or deburring, an
internal corner's rounding or relief) without a fillet or a chamfer in the
design (ISO 13715). It is drawn by ISO 13715 whatever the drawing's
standard: choosing the type puts that notation on the sheet.

- **Added** (`add_drawing_annotation` with `"type": "edge_break"`):
  `drawing`, `view`, `picks` (one: an edge, a corner or a point, or a sheet
  point the view picks there), `at` (where the reference line starts, sheet
  mm), `edge_break` (below; an undercut's sign alone, `-`, when left out),
  `height`; one undo step `Add edge break symbol 3 to Drawing1`.
- **Edited** (`edit_drawing_annotation`): `edge_break` (the whole
  requirement: what is not given goes), `move`, `at`, `picks`, `height`;
  `Edit edge break symbol 3 of Drawing1`, `Move edge break symbol 3 of
  Drawing1`.

**The requirement** (`edge_break`, `EdgeBreak` in
`core/model-leaves/src/drawing/edge_break_def.rs`):

- `deviation`: `passing` (`+`: excess material permitted, an undercut
  not), `undercut` (`-`: material removal required, a passing not) or
  `either` (`±`: both permitted), ISO 13715's Table 1.
- `upper`, `lower`: the limit deviations, signed (a passing positive, an
  undercut negative), in the drawing's length unit as given, not 0 and at
  most 10000 either way. One limit: a passing's `upper` (`+1`, the lower
  being 0), an undercut's `lower` (`-0.5`, the upper being 0). Both: a
  range, `upper` the larger number (a passing `0 < lower < upper`, an
  undercut `lower < upper < 0`); `either` takes both always, `upper` more
  than 0 and `lower` less. `passing` and `undercut` may have none (the
  sign alone).
- Refused: limits that do not fit the type (a passing's below 0, an
  undercut's above 0, a lower limit alone of a passing, an upper alone of
  an undercut, the upper not above the lower), `either` without both, 0,
  `edge_break` on another type (`only an edge break symbol has a type of
  edge and limits`), on a text note.

**How it is drawn** (`mitcad_model_drawing::edge_break`): the arrow on
the pick's point nearest where it was clicked, its line to the reference
line's start (`text_offset` from the arrow, paper mm; 10, 8 when not
moved), the reference line running away from the arrow. On it the symbol
of ISO 13715's basic indication: a line 0.3 letter heights above the
reference line, an upright line from its left end (2 letter heights high,
3.3 with two limits), the reference line running on 0.5 letter heights
beyond it at the leader's end. In its corner (the standard's area a1), 0.4
letter heights right of the upright line: the sign alone, one limit after
its sign (`+1`, `-0.5`), equal sizes of `either` once (`±0.05`), else the
upper limit over the lower, each with its sign (`-0.1` over `-0.5`, `+0.3`
over `-0.1`). Sizes are written with up to four decimals, no trailing
zeros, and a hyphen-minus for the minus (the sheet fonts of every export
have it). The group's class is `edge-break-symbol`; every part is a thin
line, the filled arrowhead or a text, so the PDF, SVG, DXF and DWG exports
and prints carry it as drawn. The `drawing` query's `label` writes it in
words: `undercut -0.1 / -0.5`, `passing or undercut ±0.05`.

Moved as a weld symbol's reference line is (`move`, a drag snapping its
leader to 45° steps in `drawing_snap`, `at`), turned with its view; it
follows its pick as every annotation does, and is broken when the pick is
gone. Not drawn: ISO 13715's direction of a passing or undercut (its areas
a2 and a3) and its general indication for all edges of a part.

Tests: `core/model-leaves/src/drawing/edge_break_def.rs` (the texts and checks),
`core/model-drawing/src/edge_break_tests.rs` (the layout),
`core/model-tests/drawing-views/src/edge_break_symbol_tests.rs` (external
corners and an internal corner of a dovetail groove's section, edited,
moved, undone, saved, broken and exported),
`app/tests/drawing_edge_break_tools.cpp` (the tool and its panel's fields).

## Weld symbols on drawing views

A drawing annotation of the type `weld` on a view, drawn by the drawing's
standard (`edit_drawing`'s `standard`, a template's default): **ISO 2553**
under `iso`, **AWS A2.4** under `asme`. [`propose_drawing_welds`](#propose_drawing_welds)
proposes them for BUILD's joints or the model's welds.

- **Added** (`add_drawing_annotation` with `"type": "weld"`): `drawing`,
  `view`, `picks` (one: an edge, a corner or a point, or a sheet point the
  view picks there), `at` (where the reference line starts, sheet mm),
  `weld` (below; a fillet on the arrow side when left out), `height`; one
  undo step `Add weld symbol 3 to Drawing1`.
- **Edited** (`edit_drawing_annotation`): `weld` (the whole symbol: what
  is not given goes), `move`, `at`, `picks`, `height`, `slide` (its
  arrow along its pick); `Edit weld symbol 3 of Drawing1`, `Move weld
  symbol 3 of Drawing1`.

**The symbol** (`weld`, `WeldSymbol` in `core/model/src/drawing/annotate_def.rs`):

- `arrow_side`, `other_side`: each side's weld, at least one: `symbol`
  (`fillet`, `square` (I), `v`, `bevel` (half V), `y`, `u`, `j`,
  `flare_v`, `flare_bevel`, `plug` (plug or slot), `spot`, `seam`,
  `back_weld`, `backing`, `surfacing`, `bevel_root_face_left` and
  `bevel_root_face_right` (a bevel with a broad root face, its chamfer on
  the left or on the right)), `size` (a fillet's throat or leg, a groove's
  depth of preparation, a spot's or plug's diameter, a seam's width, a
  surfacing's thickness), `measure` (a fillet's only: `throat`, the
  default, or `leg`), `leg2` (a fillet's second leg where the two differ,
  beside a `size` that measures its `leg`), `penetration`, `count` (welds of an intermittent
  weld, spots, plugs: 1 to 10000), `length`, `pitch` (from one weld's
  middle to the next, more than `length`, given with it), `contour`
  (`flush`, `convex`, `concave`), `finish` (`chip`, `grind`, `hammer`,
  `machine`, `roll`, `unspecified`: its letter C, G, H, M, R, U),
  `toes_blended`. Sizes are more than 0 and at most 100000, in the
  drawing's length unit as given.
- `all_around` (a circle where the arrow's line meets the reference
  line), `field` (a field weld's flag there), `staggered` (both sides'
  intermittent welds staggered: welds on both sides), `tail` (a process
  number or a note, 1 to 200 characters; no tail when left out), `joint`
  (the BUILD joint a proposal is of, `build_junctions`' id, or
  `"weld:<uid>"` for a model's weld).
- Refused: no weld on either side, a size not more than 0, a `measure` of
  a symbol that is no fillet, a pitch not more than the length or without
  it, staggered with one side, an empty tail, `weld` on another type
  (`only a weld symbol has welds`), on a text note.

**How it is drawn** (`mitcad_model_drawing::weld`): the arrow on the
pick's point nearest where it was clicked, its line to the reference
line's start (`text_offset` from the arrow, paper mm; 12, 10 when not
moved), the reference line running away from the arrow. Sizes stand left
of the symbol, lengths right of it, read from below whichever way the
line runs; a fillet's, a bevel's and a J's upright leg is on the left. A
bevel with a broad root face is a full-height upright with its sloping
branch leaving it partway up (where a Y's branches leave its stem):
`bevel_root_face_right` has its branch on the right of the upright (the
form ISO 2553 draws), `bevel_root_face_left` on the left. The hand is as
read on the sheet: it stays on either side of the line and whichever way
the line runs. Both are grooves (`s8` under ISO 2553, `10 (8)` under AWS
A2.4); under ISO 2553 the same hand on both sides is a symmetrical weld
(no dashed line), opposite hands are two kinds (the dashed line drawn).

- ISO 2553: the arrow side's weld stands on the continuous reference line
  (above it), the other side's hangs from the dashed identification line
  under it; a symmetrical weld (both sides of one symbol) has no dashed
  line. A fillet's size `a5` (throat) or `z7` (leg; `z6×4` with
  a second leg), a penetration `s8` (a
  groove's in place of its depth), a spot's or plug's `d6`, a seam's
  `c4`; an intermittent weld `4×50 (100)`: count, length, the gap between
  welds. Staggered intermittent welds: both sides' symbols in one column
  and ISO 2553's staggered mark, a `Z` through the reference line from the
  top of the arrow side's texts to the bottom of the other side's (under
  the dashed line when there is one), between each side's `4×50` and its
  `(100)`.
- AWS A2.4: one reference line, the arrow side's weld below, the other
  side's above; a fillet's leg bare (`5`, two legs `6×4`, a throat in
  parentheses), a
  groove's depth and its effective throat `10 (8)`; an intermittent weld
  `50-150`, a count after it in parentheses; staggered welds with the other
  side's symbol offset along the line.
- Both: a contour beyond the symbol, the finish's letter beyond it,
  blended toes as two small arcs; all around and the field weld's flag at
  the arrow's end of the line, the tail's fork and text at its other end.
  The group's class is `weld-symbol`; every part is a thin line, an arc, a
  filled flag or a text, so the PDF, SVG, DXF and DWG exports and prints
  carry it as drawn. The `drawing` query's `label` writes its welds in
  words: `fillet a5 (arrow side) / all around / 141`.
- Moved as a leader note's text is (`move`, a drag; its leader does not
  snap to 45 degrees: `led` in `drawing_spacing.rs`), placed with `at`;
  turned with its view; it follows its pick as every annotation does, and
  is broken when the pick is gone. Its arrow slides along its pick
  ([Leaders and symbols](#leaders-and-symbols)).

The application (`app/COMMANDS.md`, *Drawings*): the Drawing tab's Symbols
group, **Weld Symbol** (`drawing.weld`) and **Propose Welds**
(`drawing.propose_welds`). Pictures of every symbol by both standards:
`tools/look-drawing-weld.sh` (the example
`core/model-drawing/examples/weld_look.rs`).

Code: `AnnotationType::Weld`, `WeldSymbol`, `WeldSide` and their checks
(`annotate_def.rs`), `core/model-drawing/src/weld.rs` (the layout by both
standards), `annotate.rs` (its place, move and turn),
`drawing_annotations.rs` (the commands' `weld`, the label). Tests:
`core/model-drawing/src/weld_tests.rs` (every basic symbol on its side by
both standards, mirrored from one to the other, each its own shape; the
identification line; sizes and lengths by each standard; all around, the
flag, the tail; a line running left; contours, finishes, blended toes;
staggered: AWS A2.4's offset, ISO 2553's staggered mark and its place
between the texts; the checks), `core/model-tests/drawing-views/src/weld_symbol_tests.rs`
(a weld symbol on an edge under ISO and ASME, the default fillet, edited,
moved, the design file, the SVG, DXF and PDF exports, refusals),
`app/tests/drawing_weld_tools.cpp`.

### `propose_drawing_welds`

| Command | Fields | Result |
|---|---|---|
| `propose_drawing_welds` | `drawing`, `view`, `members` (components of BUILD parts) and/or `picks` (annotation picks on the view, each the member its body is of); every joint the view shows when both are left out; `weld` (what each new proposal gets; a fillet on the arrow side when left out); `from_model` (the model's Weld features instead of BUILD's joints) | `annotations` (the new ids), `updated` (proposals whose edge was found again), `removed` (proposals of joints no longer there), `skipped` (`{"joint", "why"}`); one undo step `Propose weld symbol 3 in Drawing1`, `Propose 4 weld symbols in Drawing1`, `Update the proposed weld symbols of Drawing1`; nothing changed, no step |

**BUILD's joints** (`core/model-api/src/drawing_welds.rs`): of the joints
`build_junctions` finds among the members (all when none are given),
those whose two parts the view shows (where the part's occurrence places
its body under the drawing's component) get a weld symbol on an edge of
the joint: of the meeting part's edges, those that lie on the other part
(every point within its box, within 0.01 mm; else the other way round), of
them one the view draws as a visible line, the longest seen; the arrow at
its middle. A fillet on the arrow side by default (`weld` for another or
for sizes and a tail), all around where those edges close a loop (the
meeting part's section round its end), `joint` the joint's id. Members
side by side (two sides crossing, `cross`, share no edge; and any joint
whose whole edges do not close a loop) are welded where they touch: the
runs of each member's edges within the other member's box in that
member's own coordinates (an edge along a face of the box within 0.01 mm
kept along it, runs under 0.1 mm left out; one run where both members'
edges coincide), the contact's outline. When those runs close a loop, the
fillet is all around and its arrow at the middle of one of them (chosen
as above); else the whole edges stand as above. A joint is `skipped` with
words naming it: `the cross joint of Rail and Post: the members touch
along no edge, so no weld can be placed` when neither whole edges nor
runs are found, `the view shows no edge of the T joint of Rail and Post`
when the view shows none of them.

A frame's plates ([Frame plates](build.md#frame-plates)) have joints too:
each base, end or splice plate and gusset with every member it touches, and
two end plates that face each other, but not with what its bolts hold it
to. Their ids are `<component>:member|<component>:plate` (a base or an end
plate with its own member) or `<component>:plate|<component>:member`;
`build_junctions` does not list them. A plate among `members` or `picks`
gets the welds of its own joints, a member those of its plates too.

**The model's welds** (`"from_model": true`): each Weld feature
([Weld](solid-features.md#weld)) that is built and whose first part the
view shows gets the symbol its definition gives, its arrow on one of its
joint edges the view draws as a visible line (the longest seen; where the
weld cut its joint edges away, as a groove's preparation and a fillet's
penetration do: on an edge a solid groove's preparation left between their
faces and its own, else on the longest edge seen of its bead), keyed by the
weld (`joint`: `"weld:<uid>"`). A fillet is written by its leg (`z`; by both
legs, `z6×4`, where they differ; the bead's `penetration` under the part is
not in the symbol, whose `s` for a fillet is measured another way), a
groove as a V (a bevel butt when only one part is bevelled, a square butt
at an angle of 0) of its depth, spots as a
spot of their diameter with their count on the arrow's joint edge, a
stake weld as a seam of its width; an intermittent weld with its count on
that edge, its length and pitch; on the arrow side, the other side or both
as the weld's `side`, with the weld's `contour` (none where the weld says
none, Flush for one 0 high); all around when its joint edges close; its process
as the tail. Sizes are in the sheet's length unit (else the design's).
`picks` (picks of parts on the view) limits the proposal to the welds of
those parts; `weld` and `members` are refused with `from_model`.

**On a section view** a symbol goes on an edge the section shows: behind its
planes, and in front of them too on a part it leaves whole (not sectioned)
and draws.

**Proposing again**: a proposal keeps its symbol as edited (its edge found
again when its pick is gone), a new joint or weld gets one, and the
proposals of joints no longer there (of the members asked for) or of welds
no longer built or no longer in the design go; all in one undo step. A
proposal is an ordinary weld symbol: edited, moved and deleted as one.

Tests: `core/model-tests/build-frames/src/weld_proposal_tests.rs` (a
two-member T: one fillet all around keyed by its joint, a member picked,
proposing again keeping an edited one, a deleted one back with the weld
asked for; two members crossing side by side: a fillet all around where
they touch; a joint touching along no edge skipped in words naming it; a
member a section leaves whole),
`core/model-tests/drawing-views/src/model_weld_symbol_tests.rs` (a symbol
from the model's weld),
`core/model-tests/drawing-views/src/section_beads_7008_tests.rs` (on a part
left whole in each kind of section).

## Tables on drawing views

Hole tables, parts lists, bend tables and balloons on a drawing's views
(`core/model-leaves/src/drawing/tables_def.rs`, `core/model-drawing/src/tables.rs`,
`api/drawing_tables.rs`, `api/drawing_bend_table.rs`; a bend table's
`BEND_COLUMNS` and `check_bends` in `tables_def.rs`). Each is an
annotation of its view: it takes the same commands, is kept, saved,
undone, compared and copied with a component as the others are, and a
view's deletion takes it along. Its rows are worked out from the model
whenever the sheet is drawn, so it follows the design.

| `type` | Picks | What it is |
|---|---|---|
| `hole_table` | none, or one point: its origin | the round holes of the bodies the view shows that the view sees end on (`Kernel::round_holes`, with the threads of the `threads` query), where it shows them (in a detail's circle, beside breaks, behind a section's plane), tagged in the view beside each hole and listed |
| `parts_list` | none | the components the view shows, each once with how many of its occurrences the view shows, and the parts to buy of what it shows (purchased items of designs, a printable bearing's balls: [Purchased items of a design](linked-designs.md#purchased-items-of-a-design)); numbered |
| `bend_table` | none | the bends of the Flat Pattern its view shows, a row per bend in the bend order ([Bend Order](sheet-metal.md#bend-order)) |
| `balloon` | one: an edge or a face of a component's body | that component's number in a parts list, in a circle on a leader to the pick |
| `parameter_table` | none, and no view: it is on the sheet | the design's parameters with their values ([Parameter tables on drawings](#parameter-tables-on-drawings)) |

`add_drawing_annotation` takes a table's place, `at` (its upper left
corner on the sheet, mm; needed), and `table`, its settings:

- `columns`: the columns shown, in order. A hole table's: `tag`, `x`,
  `y`, `size` (`Ø6.6`, with a counterbore or countersink), `depth`
  (`THRU` or the depth), `thread` (the designation, `-` without). A parts
  list's own: `item`, `quantity`, `name` (a library part's designation,
  else the component's name), `part_number` (the component's own `Part
  number`, else its library or BUILD entry's), `description` (the property
  `Description`), `material` (the computed `Material`); any other column
  is a property of the components, `Key` or `Set/Key`, as the `parts_list`
  query's `properties` give them (its header the key in capitals; `Kind`
  and `BOM Structure` among them: [Bills of Materials](#bills-of-materials)).
  A bend table's: `order`, `direction` (`UP`, `DOWN`), `angle` (`90°`) and
  `radius` (in the sheet's units), any of them in any order. Left out:
  all of a hole table's and a bend table's; `item`, `quantity`, `name`,
  `description`, `material` of a parts list's.
- `sort` (a column; a hole table's tags, a parts list's names, a bend
  table's `order` when left out or `null`) and `descending` (false):
  numbers first, by value, then tags by their letters and numbers, then
  other text alphabetically (cells alike in that order by their texts as
  they are). A table sorts by a column it does not show too. A parts list
  is numbered in that order; sorted by `item`, it is numbered by name and
  `descending` lists it from the last number up.
- A hole table's `tags`: `by_size` (default: a letter per size, depth and
  thread, A, B, … without I, O and Q, then AA, AB, …, and a number per
  hole of it along the view's x and then y: A1, A2, B1) or `numbers` (1,
  2, … in that order); `origin` when it has no pick: `corner` (default:
  the view's lower left corner, marked with a cross) or `model` (the
  drawing's component's origin). Its X and Y are measured along the view's
  axes from its origin, in the sheet's unit; a picked origin is a point of
  the model, found again on every draw.
- A parts list's `levels`: `top` (default: the components of the
  occurrences right below the view's subject: a view of an occurrence
  lists what is in it, as do its balloons) or `parts` (the components
  whose bodies the view shows, at any depth); the bodies of the drawing's
  own component are rows of their own (their name and material). On a
  section, a detail or a broken view it lists only the bodies the view
  shows something of: those whose own projection keeps a line behind the
  plane, inside the circle or beside the breaks. The components' BOM
  Structures act on its rows and balloons ([Bills of
  Materials](#bills-of-materials)).
- A parts list's `group_identical` (false): rows of equal parts combined
  (the `parts_list` query's measured key, [Bills of
  Materials](#bills-of-materials)) at both `levels` (`top` keys a
  first-level assembly with what it holds; `parts` as the parts-only
  view), only rows of the same BOM Structure, every grouped source and
  placement keeping the grouped item number for its balloons. Row levels,
  sorting and shown property columns apply as without it. Equal library
  parts are one row without it too, each one's balloon with the row's
  number ([The parts list](linked-designs.md#the-parts-list)).
- `title`: over the table; its own, `HOLES (mm)` (the sheet's unit),
  `BILL OF MATERIALS` or `BENDS (mm)`, when left out or `null`; `""` (or
  only spaces): no title at all ([A drawing table without a
  title](#a-drawing-table-without-a-title)).
- `column_formats` and `row_height`: [A table's columns and
  rows](#a-tables-columns-and-rows).
- Refused: a table without its place, a hole table's unknown column, a
  sort column a table does not have, a parts list's tags or origin, a hole
  table's levels, a bend table's tags, origin, levels or grouping, `table`
  on another type, a hole table on a pictorial view (it sees no hole end
  on), and a bend table on a view that shows no Flat Pattern (`a bend
  table lists the bends of a Flat Pattern: this view shows no Flat
  Pattern; …`).

A parts list added with `"balloons": true` (false when left out) places a
balloon on each of its rows in the same undo step (`Add parts list 6 and
2 balloons to Drawing1`): on the first straight edge, drawn as a visible
line, of the row's bodies that the list counts (on a section, a detail or
a broken view those it shows something of); their circles in one column
15 mm right of the view's box, 12 mm apart from its top down, the highest
arrow first, so that they cover neither one another nor the view
(`text_offset`). A row whose bodies show no such edge gets none, nor does
a Reference. The result lists their ids, `balloons`; `balloons` on another
type is refused.

`edit_drawing_annotation` takes `table` with what changes, `picks` (a
hole table's origin; `[]`: none), and `move` or `at` (a table's place on
the sheet: whatever its picks), and for a parts list
`add_missing_balloons` ([Missing balloons](#missing-balloons)); undo steps
`Add hole table 5 to Drawing1`, `Edit parts list 6 of Drawing1`, `Move
balloon 7 of Drawing1`. A balloon is dragged as a note is: its circle's
place is kept from its pick (`text_offset`, 12, 10 mm when left out), so it
moves with its component; its arrow slides along its edge ([Leaders and
symbols](#leaders-and-symbols)).

A balloon's number is its component's row (by the parts list's
`levels` and its components' BOM Structures): in a parts list of its own
view first, else of another view of its sheet. A balloon whose pick is
gone (its occurrence deleted, its body no longer shown), that no parts
list of its sheet lists (`no parts list on the sheet lists Pin`) or that
points at a Reference (`Fixture is a reference: its parts list gives it no
number`) is **broken**.

A base view along a given direction that looks square at a planar face of
a body it shows counts as orthographic, as one along an axis does: its
lengths in that face's plane are true. On a section, a detail or a broken
view, which bodies a parts list counts and a body's own cut faces (picks)
come from each body's own projection there, kept in a bounded cache of
their own by the body's version and placement and the view, apart from
the views' projections. A placed body's holes are kept in the document's
projection cache by its shape version, placement and threads, so a sheet
drawn again finds them once; a search that fails is not kept, so it is
tried again on the next draw and its warning names the body as it is then.

The `drawing` query's entry of a table has `columns` (shown), `available`
(`column`, its shown `header` and its own `default_header`: its type's
own and a parts list's property columns), `sort`, `rows` (how many), a
parts list's `empty_columns` (its shown `part_number` and `description`
columns that have an empty cell, for the panel's hint), a bend table's
`cells` (the rows' texts), `grid` ([A table's columns and
rows](#a-tables-columns-and-rows)), `shown_title` and `default_title`
([A drawing table without a title](#a-drawing-table-without-a-title))
and `label`: a hole table's rows' cells
(`A1 20 15 Ø6.6 THRU -; A2 60 5 Ø6.6 THRU -`, `no holes`), a parts list's
numbers, names and quantities (`1 Pin x1; 2 Plate x2`, `no components`), a
balloon's number. Groups: `hole-table` (its title, cells, tags at their
holes and its origin's cross), `parts-list`, `bend-table`, `balloon`, each
`A<id>`; every export writes them. File › Export Drawing keeps its own
sheet-wide hole table (`annotations`' `hole_table`: every orthographic
view's holes, tagged per view), which is not one of these.

Files: an annotation's `table` (`place`, `columns`, `sort`, `descending`,
`tags`, `origin`, `levels`, `title`, `group_identical`, `column_formats`,
`row_height`; each at its default left out).

Tests: those in `core/model-drawing/src/tables.rs` (a table drawn, its
settings checked, cells sorted), `api::drawing_tables::tests` (size
letters), `core/model-tests/drawing/src/table_tests.rs` (a hole table's
tags, rows, origins, columns, sort and title, its origin following the
model, moved, saved, undone, holes gone; refusals; a parts list of an
assembly's view with balloons, sorted the other way and a property column,
a placement deleted and undone, a balloon without its list, the export, a
parts list that places its balloons),
`core/model-tests/drawing-views/src/follow_up_tests.rs` (hole tables on
section, detail and broken views; two parts lists on one sheet and their
balloons; a section's parts list; a hidden sort column and the item sort;
a view square to an inclined face; a copied component's drawing with
tables, balloons and re-lettered datum labels; an unchanged letter on a
shared file; the caches of geometry and holes; tables in PDF and DXF),
`core/model-tests/drawing/src/bom_structure_tests.rs` (a drawing's parts
list at both levels and its balloons), `app/tests/drawing_tools.cpp`,
`tools/ui-drawings-test.sh` (a hole table on a top view that empties when
the hole is suppressed; a parts list with its balloons, undone; a parts
list and a balloon on an assembly, exported, the list following a deleted
placement and its balloon broken), `tools/ui-windows-drawings-test.ps1`.

### A table's columns and rows

A hole table's, a parts list's and a bend table's `table` take each
column's own formatting and the rows' least height:

```json
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 7,
 "table": {"column_formats": {
             "item": {"align": "center"},
             "quantity": {"align": "right", "header": "QTD"},
             "description": {"width": 60, "header": "DESCRIÇÃO"}},
           "row_height": 8}}
```

- **`column_formats`**: by the column's key (`item`, `size`, `order`, a
  property's `Key` or `Set/Key`), so that the formatting follows the
  column when `columns` shows it in another order, when it is hidden and
  shown again, when the rows change or sort, and when its header is
  renamed; sorting stays by the key. Each takes `width` (mm on the sheet,
  `null`: Auto, as wide as its widest text), `align` (`left`, the default,
  `center`, `right`: the header and the cells) and `header` (the text
  shown, its case and accents as typed, trimmed; `null` or an empty text:
  the column's own). What is given changes; `null` for a column sets all
  of its formatting back. A column's formatting that is all default is
  left out; a hole table and a bend table refuse a key that is not one of
  their columns (`a column's formatting names a column the table cannot
  show`).
- **`row_height`**: the least height of the body rows, mm on the sheet
  (`null`: Auto, one line's 5 mm at the default text height). A row whose
  texts wrap to more lines is taller; the header row stays as high as its
  lines.
- **Fit.** A column with a width wraps its header's and cells' texts
  between words, an unbroken word (a long part number) between its
  letters, and its row grows to show every line; a text that fits stays as
  it is. A width narrower than the cell's padding and one wide letter at
  the table's text height (`tables::min_column_width`: 3 mm and a `W`,
  scaled by the text height over 3.5 mm) or a row height lower than one
  line (`min_row_height`, 5 mm scaled) is refused when it is typed (`a
  column is too narrow for its text and padding: it takes 6.29 mm at
  least`); a text height set larger later widens such a column on the
  sheet without changing what is kept. Widths and the row height are sheet
  lengths: Text Height (mm) does not scale them. Not lengths (zero,
  negative, over 1500 mm), and a header of spaces only, are refused by the
  table's check.
- **Default formatting**: columns as wide as their texts, rows of 5 mm
  (scaled), every text at the left.
- **The `drawing` query** gives each table's entry `grid` (`x`: its
  columns' borders from left to right, `top`, `bottom`, sheet mm), what a
  drag of a column's border takes, and `available` lists each column's
  shown `header` with its own `default_header`. The sheet, the print and
  the exports write the same laid-out group (the texts' `anchor` is
  `start`, `middle` or `end`).

Code: `ColumnFormat`, `CellAlign`, `TableSettings::column_formats`,
`row_height`, `check_formats` (`tables_def.rs`), `TableData::formatted`,
`wrap`, `grid`, `table_edges`, `check_fit`, `lay_out_table` (`tables.rs`),
`TableEdit`, `ColumnFormatEdit` (`drawing_tables.rs`), the fit check in
the add and edit paths, `grid_entry`, `available_column`
(`drawing_annotations.rs`), `drawing_bend_table.rs`. Tests:
`tables::tests` (`columns_take_their_own_width_alignment_and_header`,
`widths_and_heights_too_small_for_their_text_are_refused`) and
`table_format_4704_tests` (`model-tests/drawing`: a bill of materials with
a property column, alignment, Portuguese headers, a wrapped long header, a
reordered column, the last column widened, undo and redo, refusals,
cleared fields, saved and read again; a hole table; in the exported
files: `template_table_formats_5676_tests`).

### Missing balloons

A parts list's rows follow the design, its balloons do not: a row added
after the list was placed with `"balloons": true` (or after its balloons
were placed by hand) has none. `edit_drawing_annotation` on a parts list
with `"add_missing_balloons": true` fills the gaps once, on the list's own
view; the model never does it on its own when the design changes.

- Its rows are its numbered items, grouped rows once by their number. A
  part to buy has no body to point at and a Reference has no number:
  neither is missing.
- A balloon on the list's view covers the row whose number it shows, as
  the sheet resolves it (the first parts list of the view that lists what
  it picks), a hidden balloon too; a broken one covers nothing. Balloons
  on other views and sheets are not counted.
- Each row without one gets one balloon on the first straight edge of its
  bodies the view sees, a visible one first, as `"balloons": true` chooses
  it; its circle in the same column right of the view, the highest arrow
  first, at the first place where it keeps 1 mm clear of every other
  balloon's circle on the view (hidden ones and the new ones included). On
  a list without balloons that is where `"balloons": true` would have put
  them.
- Existing annotations keep their picks, places and visibility; the list's
  settings do not change.
- The balloons added are one undo step (`Add missing balloon 9 to
  Drawing1`, `Add 3 missing balloons to Drawing1`); when every row is
  covered nothing changes and no undo step is made.

The result is `{"drawing", "annotation", "balloons", "unfilled"}`:
`balloons` the new balloons' ids, `unfilled` the rows left without one,
each `{"item", "reason"}` with its item number and why: `no_edge` (its
bodies show no straight edge in the view), `other_list` (a balloon on its
bodies would show the number of a parts list before it on the same view)
or `no_room` (no place clear of the other circles).

`add_missing_balloons` is given alone (with anything else to change:
`add_missing_balloons is given alone: nothing else changes with it`), on a
parts list (`only a parts list adds its missing balloons`) on a shown view
(`the parts list's view is hidden: show it again to add balloons on it`).
`false` is an ordinary edit.

```json
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 6, "add_missing_balloons": true}
```

The app's Bill of Materials has **Add Missing Balloons** in its context
menu on the sheet (app/COMMANDS.md). Code:
`core/model-api/src/drawing_annotations/balloon_fill.rs`
(`BalloonFill::add_missing_balloons`; `balloon_edge`, shared with
`balloons_for`). Test: `core/model-tests/drawing/src/missing_balloons_3646_tests.rs`
(rows added after the list renumbering its balloons and filled once, a
second call adding none, undo and redo; an empty column filled as
`"balloons": true` fills it; a hidden balloon covering its row and the new
circle clear of it; a subassembly in a part's place at both row levels;
grouped rows and a Reference; rows without an edge and rows another parts
list numbers named; the refusals).

## Drawing annotations' commands and queries

### `add_drawing_annotation`

| Command | Fields | Result |
|---|---|---|
| `add_drawing_annotation` | `drawing`, `view` (or `sheet` (0) for what goes on the sheet: a `text` note, a `finish` symbol, a `line`, `arc` or `rectangle`, a `parameter_table`), `type` ([the types](#annotations-on-drawing-views)), `picks` (picks or sheet points), `picked_at`, `along`, `reference` (a linear dimension's edge for `parallel_to_edge` and `perpendicular_to_edge`: a pick or a sheet point on it), `at` (a sheet point: a dimension's line and text there, a leader's text, a symbol, a table's upper left corner), `on_grid`, `series` (`baseline`, `chain`), `format`, `tolerance`, `text`, `height`, `letter`, `frame`, `finish`, `weld`, `edge_break`, `terminator`, `reverse_a`, `reverse_b`, `arrows`, `table`, `parameter_table`, `balloons`, `points`, `refs`, `pen`, `width`, `pattern`, `angle`, `spacing`, `color` | `annotation` (its id), `annotations` (all of a series, a rectangle's four lines), `balloons` (a parts list's); undo step `Add dimension 3 to Drawing1`, `Add note 4 to Drawing1`, `Add 2 dimensions to Drawing1` |

What each type takes and how it is drawn: [Annotations on drawing
views](#annotations-on-drawing-views) and its subsections; the picks:
[Picks on drawing views](#picks-on-drawing-views); a text note on the
sheet: `"type": "text"`, `sheet`, `at`, `text`, `height` (the drawing's
text height, else 3.5 mm). Refused besides the types' own checks: a type's
field on another type (each check says so in words), a type's picks it
does not want (`picks_of` against the type's `wants`), a pick the view
does not show, and on a pictorial view a horizontal or vertical linear
dimension, an ordinate and an angle.

### `edit_drawing_annotation`

| Command | Fields | Result |
|---|---|---|
| `edit_drawing_annotation` | `drawing`, `annotation`, and what changes: `move` (`[dx, dy]`, a drag on the sheet), `shift`, `slide` (a leader's tip along its pick), `at`, `picks` (re-attached), `type` and `view` (with `picks`), `along`, `reference` (a new edge for `parallel_to_edge` and `perpendicular_to_edge`), `format` (the fields that change; `null` back to the default), `tolerance` (`null`: none), `text`, `height`, `letter`, `frame`, `finish`, `weld`, `edge_break`, `terminator`, `line_offset`, `text_offset` (`null`: the default), `text_width`, `text_align` (a note's box, below), `arrows` (`null`: Auto), `reverse_a`, `reverse_b`, `supplementary`, `reach`, `pattern`, `color`, `hidden`, `table`, `parameter_table`, `add_missing_balloons`, `points`, `refs`, `pen`, `width`, `angle`, `spacing`; a text note's `text`, `at`, `move`, `height` | `drawing`, `annotation`, a slide's `warning`, `add_missing_balloons`' `balloons` and `unfilled`; undo step `Move dimension 3 of Drawing1` (a move alone) or `Edit dimension 3 of Drawing1` |

Each field is described with what it sets: [Leaders and
symbols](#leaders-and-symbols) (`slide`, `terminator`, `finish`),
[Dimensions](#dimensions), [Colours, letters and hidden
annotations](#colours-letters-and-hidden-annotations), [Tables on drawing
views](#tables-on-drawing-views), [Lines, arcs, texts, rectangles and
hatches](#lines-arcs-texts-rectangles-and-hatches), [Centre marks,
centrelines and extensions](#centre-marks-centrelines-and-extensions).
The commands move a leader's text exactly as told; the application's drags
ask [`drawing_snap`](#drawing_snap) first.

**A note's box** (`text_width`, `text_align`; a leader note alone, refused
in words for another type). `text_width`: 5 to 1500 mm of paper, the width
its text is written in; `null`: as wide as its widest line. Each typed line
is broken between words where it would be wider, measured as it is drawn
(its height, bold and italic, the properties and parameters filled in), a
word wider than the box between its letters; the typed breaks stay and
`text` stays as typed. The box grows upward from the shoulder, which is as
long as the box; the arrow's tip and the shoulder's start do not move.
`text_align`: `left`, `center` or `right` in the box; `null`: Auto, from the
leader's side (left of the text for a note right of its target, right of it
for one on the left). The `drawing` query gives a note's box as `text_box`
(its lower left and upper right corner, mm), inside its `box`; the
application drags its outer edge. The sheet, print and every export write
the same lines. Code: `note_lines`, `note_text_box` and `leader_text_in` in
`core/model-drawing/src/annotate.rs`; tests:
`core/model-tests/drawing/src/drawing_standards_8119_tests.rs`.

**Re-attach** (`picks`, the drawing's Re-attach…): an annotation on a view
takes other picks without being made again, its settings and place kept.
Its `line_offset` (a dimension line's place across it, an angle's arc
radius) and its `text_offset` stay as they were; a note's text and a
balloon's circle stay where they stand on the sheet, their `text_offset`
worked out from the new arrow tip (as when the tip is dragged), when the
old first pick is still found (a broken one's text keeps its offset from
the tip). The tip's place along the pick (`tip_along`) is found again on
the new pick; so is a surface finish's stand. Its format, tolerance,
texts, a frame's and a weld's specification, a finish's requirement and a
datum's letter are untouched; one undo step `Edit <annotation> 3 of
Drawing1`. A balloon's number follows its new pick's component through the
Bill of Materials, as for a new one. A text note on the sheet refuses
picks, and so does a table.

```json
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3,
 "type": "dimension", "picks": [{"body": "F2.b0", "edge": "E{F2:side0|F2:end}"}]}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 5, "view": 2,
 "picks": [{"body": "F2.b0", "edge": "E{F2:side1|F2:end}"}]}
```

- **`type` with `picks`**: a Linear, Angle, Radius or Diameter dimension
  re-attached with a type. `dimension` lets the picks choose it as a new
  dimension's Auto does ([Dimensions chosen by their
  picks](#dimensions-chosen-by-their-picks), without a placing click);
  `linear`, `angle`, `radius` or `diameter` takes that type, its picks
  checked as for a new one (`Want`). The same type as before keeps every
  setting (its direction too, unless the old horizontal or vertical one
  measures nothing between the new picks: then the new picks' own, as a
  new one's). Another type keeps the settings it has (format, tolerance,
  texts, height, colour, the text's place `text_offset`) and drops those
  it lacks or reads otherwise: the dimension line's place (`line_offset`,
  an angle's arc radius), the direction (a linear one's from its picks as
  a new one's), the arrows' side where the type takes none, an angle's
  sector; an old type's own default words (a bolt circle's `B.C.`) go with
  it. `along` given beside it is applied after (Aligned). Refused for
  another annotation type (`only a linear, an angle, a radius or a
  diameter dimension takes another type when it is re-attached, not a
  note`) and for any other type (`a dimension re-attached is a linear, an
  angle, a radius or a diameter dimension, or dimension for the one its
  picks choose, not note`).
- **`view` with `picks`**: the picks are on that view of the annotation's
  sheet; another view than its own moves the annotation from its view's
  `annotations` to that view's, in the same step: its id, letter (no new
  claim) and settings kept; a note's text and a balloon's circle stay where
  they stand on the sheet (found on its old view), the others' places
  follow their picks by their offsets as on its own view; its direction's
  turn and its old click (`at`, view mm of the old view) are dropped. A
  balloon's number is then that of its new pick, through the sheet's Bill
  of Materials (its own view's first). Refused for a view the sheet does
  not have (`an annotation is re-attached to a view of its own sheet: the
  sheet has no such view`) and for a table.
- Either without `picks`: refused (`a new type or another view is given
  with the picks it is re-attached to`); on a line, an arc or a text drawn
  outside the model: refused. One undo step, `Edit <annotation> 3 of
  Drawing1`, named by its new type.

The picks a linked design's update would leave broken are listed by
`update_link`, and a drawing's annotation takes its proposed pick through
`picks` ([Linked faces followed by their names in the design, Update
Link's preview and
Re-attach](linked-designs.md#update-links-preview-and-re-attach)).

Code: `edit_drawing_annotation`, `retyped`, `EditAnnotationCommand::kind`
and `view` (`core/model-api/src/drawing_annotations.rs`). Tests:
`core/model-tests/drawing-views/src/reattach_4574_tests.rs` (a dimension's
tolerance, format, line and text offsets kept with a new second pick,
undone in one step; a note's text kept where it stands with its arrow on
another edge; a weld symbol's welds kept; `drawing_pick` of a pick, of one
the view does not find, and its refusals),
`core/model-tests/drawing-views/src/reattach_5246_tests.rs` (a linear
dimension between two points re-attached with Auto to a hole, a diameter,
undone to the linear one in one step, and to a single edge, its length;
the type kept where the picks fit it, a Radius given; a dimension and a
note moved to another view, the note's text where it stands, moving with
its new view; the refusals), `tools/ui-drawing-reattach-test.sh`.

### `delete_drawing_annotation`

| Command | Fields | Result |
|---|---|---|
| `delete_drawing_annotation` | `drawing`, `annotation` or `annotations` | `deleted`; undo step `Delete annotation 3 of Drawing1` |

It deletes an annotation of a view, a text note or symbol of the sheet, and
a line, an arc, a text or a hatch drawn on the sheet or in a view; a line
or an arc a local section's boundary runs along is refused while the local
section is there (`a line or arc drawn in the view bounds a local section:
remove the local section first`). An annotation whose drawn pick
([Picks of drawn lines](#picks-of-drawn-lines)) named a deleted annotation
is broken.

### `drawing_pick`

| Query | Fields | Result |
|---|---|---|
| `drawing_pick` | `drawing`, `sheet` (0), `view` (the smallest drawn view there when left out), `at` (a sheet point), `type` (an annotation type: what it picks) or `want` (`any`, `point`, `line`, `circle`, `snap`, `datum`, `edge`, `dimension`, `round`, `straight`; neither given: `dimension`, the Dimension tool's Auto), `outline`, `from`, `from_edge`, `tangent`, `choices`, `quadrants`, `break`, `pick`, `prepare` | `view`, `pick`, `seen`, `at`, `items`, and what the pick is (below); `"pick": null` where the click picks nothing |

`want`: `any` (a point near the click if there is one, else an edge or a
face; when a circle or an arc nearer than the point is taken: "Which
comes first" under [What a click picks](#what-a-click-picks)), `point` (an
edge's end or a circle's centre; a circle's rim gives its centre), `line`
(a straight edge), `circle` (a circle or a round face), `snap` (a point a drawn item snaps to), `datum` (as `any`, else a
planar face seen face on with the click inside its outline), `edge` (a
model edge, whole, whatever its curve: what Edit Line changes),
`dimension` (as `any`, and a centre pattern's circle), `round` (what a
radius or a diameter measures: a circle, a round face or a centre
pattern's circle), `straight` (what an angle is between: a straight edge,
a circle or an arc seen edge on, a free-form edge drawn as a straight
line, a centre line the view draws, an edge extension's line or a straight line
drawn in the view). A `type` picks what that type wants (`radius` and
`diameter` as `round`, `angle` as `straight`, `center_pattern` circles,
`edge_extension` straight edges, `hole_callout` a circle or a round
face). What a click takes, its reach and order: [What a click
picks](#what-a-click-picks).

**The answer**: `pick` (the pick a command takes), `seen` (`point`,
`line`, `circle`, `axis`, `face`, `break_side`, `grid`), `at` (its point on
the sheet) and `items` to show it (`{"point"}`, `{"line"}`, `{"circle":
{"center", "radius"}}`, `{"arc": {"center", "radius", "start", "end"}}`,
and for a circle or an arc seen tilted `{"polyline": [[x, y], …],
"closed"}`, [Circles seen tilted](#circles-seen-tilted); sheet mm; the
centre of a circle or an arc seen end on listed as a point). The `items`
of a line, a circle or an arc carry the `pen` (a name of the `drawing`
query's `pens` table) of the lines the view draws there: of the projected
lines that lie on it, the widest one's, with the view's chosen line
styles; a line along a centre mark (`center_line`) is `chain` unless it
lies on a line of the view; an item the view draws no line under has no
`pen`; a `point` never has one (the application draws a hover's or a
pick's mark that wide at the zoom and 2 pixels more on each side, never
narrower than 2 pixels (the hover) or 2.5 (a pick), see-through). With
neither `type` nor `want`: `alone` (whether the pick makes a dimension
alone) and `next` (the refusal's words when it does not). What the pick
is: `center_line`, `pattern_circle`, `drawn_line` (`edge_extension`,
`line`, `line_end`; a circle or an arc drawn in the view `circle`,
`circle_center`, `circle_point`, `arc`, `arc_center`, `arc_point`),
`center_end`, `extension_crossing`, `intersection`,
`thread`, `tangent` (`near`, `far`), `seam`, `rim`, `corner` and `middle`
(true for an end and for the middle of the straight line drawn for a circle
seen edge on or a round face seen from the side), `edge_on` (true for a
circle seen edge on, its plane along the line of sight, drawn as a straight
line; left out for one seen tilted, drawn as an ellipse), `undrawn`,
`feature`;
with `outline: true` also `outline`, `{"body": <the body's name>, "lines":
[[[x, y], …], …]}`, the visible lines the view draws of the picked body
(each a list of sheet points; an arc in steps of at most 10 degrees; empty
when the kernel does not say which body a line is of), so that the
application shows which of bodies that meet at a corner the pick is on;
with `choices: true` also `choices` ([What a click
picks](#what-a-click-picks)).

**A stored pick.** Asked with `pick` (an object of an annotation's
`picks`) and `view` in place of `at`, it answers that pick as the view
shows it now, as a click's answer (`pick`, `seen`, `at`, `items`), or
`"pick": null` when the view does not find it (a broken pick). Refused
without `view` (`a pick is answered on its view: the view is needed`),
with `choices`, and when neither `at` nor `pick` is given. With `tangent`
it answers a round picked first as its centre or its near or far tangent
point ([Tangent Near and Tangent
Far](drawing-views.md#tangent-near-and-tangent-far)).

**Prepared ahead.** `drawing_pick` keeps a view's candidates in the
drawing cache (by its bodies, spec, place and projection); a failed
projection is not asked again until what it shows changes (a cancelled one
is). `prepare: true` (no `at`; `view` optional) works out the sheet's
views' picks ahead and answers `{"prepared": n}`; the application asks it
in a job when an annotation tool starts (`drawing_annotations/pick_cache.rs`;
tests `drawing-views/src/pick_reuse_4888_tests.rs`,
`cli.drawing_pick_reuse_reported`).

A hidden view is not found without `view`. The `drawing_corners` query
lists the points a click picks on each view ([Corners and centre lines on
drawing views](drawing-views.md#the-corners-a-sheet-shows)).

```json
{"query": "drawing_pick", "drawing": "D1", "view": 1, "at": [150.2, 153.4],
 "want": "snap", "quadrants": true}
```

Code: `PickQuery`, `drawing_pick_json`, `DrawingAnnotationsLocal::pick_choices`
(`core/model-api/src/drawing_annotations.rs`). Tests: the pick tests of
[What a click picks](#what-a-click-picks), `line_style_tests.rs`
(`a_picks_mark_carries_the_pen_of_the_lines_it_lies_on`),
`app/tests/drawing_sheet_view.cpp` (the mark's width at two zooms).

### `drawing_snap`

| Query | Fields | Result |
|---|---|---|
| `drawing_snap` | `command`: an `add_drawing_annotation` with its `at`, an `edit_drawing_annotation` with its `move`, an `add_drawing_view` with its `at` or an `edit_drawing_view` with its `move` or its `arrow_move` ([Snap to Grid for views and arrows](#snap-to-grid-for-views-and-arrows)); or `point`: `{"drawing", "at": [x, y], "view"?: id, "along"?: "x" \| "y", "slide"?: [dx, dy]}` ([A point sliding along a line](drawing-views.md#a-point-sliding-along-a-line)); `free` (false): placed as given, only the result's description | `at` (a new one) or `move` (a drag): the snapped place, or the one given; `snapped`; what that place gives (below) |

The commands place exactly where they are told; the application asks
`drawing_snap` with the command its click or drag would run and runs that
command with the answer's place. Both a `command` and a `point` are
refused (`drawing_snap snaps a command or a point, not both`), as are
another command, a point that is not two numbers and a view the drawing
does not have. Code: `core/model-api/src/drawing_spacing.rs`
(`drawing_snap`, `snap_new`, `snap_moved`, `made`, `balloon_preview`),
`core/model-drawing/src/spacing.rs` (`gauge`, `spacing`, `snap_place`,
`snap_move`), `core/model-drawing/src/grid.rs`. Class: the model's.

**What the answer says of the annotation** placed by a placing click
(`add_drawing_annotation` with `at`): `type`, `along`, a linear
dimension's `ends` (its picks' points on the sheet) and `direction` (what
it measures along, a unit vector on the sheet), an ordinate's `ends` and
`direction` ([Linear and ordinate
dimensions](#linear-and-ordinate-dimensions)), an angle's `corner`, `rays`
and `reverse_a`/`reverse_b`, `label` (what the annotation writes there as
the sheet writes it: a dimension's value with its prefix, decimals and
tolerance, its own words before and after) and a dimension's `value` (mm
or radians; neither when it would be broken), `line_offset` and
`text_offset` that place gives; with `on_grid` and Snap to Grid on, a
linear dimension's `text_offset` and `text_at` (where its text goes on the
sheet). A note's placing click, a table and a line drawn outside the model
get the place given and `"snapped": false`, unless Snap to Grid snaps
them.

**Previews of a drag.** A dimension's, a hole callout's and a balloon's
`move` answers `preview: {"group", "box"}`: the annotation laid out where
the drag puts it (snapped, or free with `free`), its `group` with the same
items as in the drawing's `groups` and its `box` the bounds in sheet mm,
laid out after applying the answer's `move`. A balloon's group is its
circle with its number (the row's of the sheet's first parts list that
lists its pick, its own view's lists first, `?` when none does) and its
leader from its anchor; its preview comes for every drag: off the grid,
with Snap to Grid on, and with `free`, and where Snap to Grid gives the
balloon no place on the grid the answer is the drag as given (`snapped:
false`, `move` as given) with its preview, as the drop then runs it. Tests:
`balloon_drag_4620_tests.rs` (twelve balloons of four Bill of Materials
rows on a view; one dragged and held at four places, each preview its own
number in its circle moved by the answer's `move` and its leader from the
rim to the arrow that stays; the drop draws it as the last preview, in
one undo step; with Snap to Grid off, on, and on with `free`),
`shaded_reuse_4558_tests.rs` (a balloon's preview with its number moved
and its leader from its anchor, drawn so at the drop).

#### Dimension spacing

A dimension placed on a drawing's view, or dragged, snaps to the spacing
of the dimension placed before it in the drawing and to multiples of it,
so that dimensions stacked beside a view lie evenly apart; no grid and no
setting. What is spaced, in paper mm, by the kind of dimension (`family`):

- `line`: a linear or ordinate dimension's line, and a diameter's or a
  radius' line across a round face seen from the side: its distance beyond
  its view's box on the side it lies. The multiples are counted from the
  box: one, two, three spacings out. The spacing snap of a radius or a
  diameter seen from the side measures the line only.
- `arc`: an angle's arc radius from the corner.
- `leader`: a radius' or diameter's text on a leader: its reach beyond the
  circle.

The spacing comes from the dimension of the same family with the highest
id in the drawing that was placed by hand (its `line_offset`, or a
leader's `text_offset`, set; a drag leaves out the one dragged). It is that
dimension's distance from the one stacked inside it on the same side of
its view (a parallel line nearer the box, an arc or a leader about the
same point), else its whole distance: three dimensions placed evenly give
their step, not the outermost one's distance. A place snaps when it lies
within 4 mm of paper (and half a spacing) of a multiple, else it stays
where it is. The first dimension of a drawing has nothing to snap to. The
answer: `family` and `beyond` (its distance as its family measures it,
when it has one); when snapped `spacing`, `multiple` and `from` (the
dimension the spacing came from).

Tests: `core/model-drawing/src/spacing.rs` (a line beyond its view's box,
multiples and the reach, a drag, stacked spacings, an angle's radius and a
leader's reach), `core/model-tests/drawing-views/src/spacing_tests.rs`
(the first dimension, the second at the first's spacing, free, two and
three spacings with the step of stacked ones, between multiples, a drag, a
note, a wrong command, a note's drag to 45 degrees).

#### Leader angles

A drag of a note's text, a datum label's square, a feature control frame,
a hole callout's text or an edge break symbol's reference line
(`edit_drawing_annotation` with `move`) snaps so that its leader runs at a
multiple of 45 degrees (0, 45, 90, … 315, counter-clockwise from the
sheet's x) when it would run within 4 degrees of one, its length kept: a
note's leader from its arrow to its shoulder, a frame's from its arrow to
the side of the frame it leaves, a datum's from its triangle's apex to the
side of its square it meets; a hole callout on a circle seen end on turns
about the centre. `free`: as dragged. The answer: `move`, `snapped`,
`text_offset`, and when snapped `angle`. A weld symbol's drag does not
snap its leader. The logic is `core/model-drawing/src/annotate.rs`
(`leader_line`, `snap_leader`, `datum_label`); tests there (a datum on a
horizontal edge with its square below left, above, left and right; a frame
left, right, above and below its arrow; drags near 45, 90 and 180 degrees
and ten degrees off) and in `spacing_tests.rs`.

#### Snap to Grid

While the drawing's `snap_grid` is on ([Snap to Grid on a drawing's
sheets](drawing-views.md#snap-to-grid):
the step `grid`; the sheet's grid through the sheet's lower left corner,
a view's through its `place`) and the query is not `free`:

- `add_drawing_annotation` with its `at`: an annotation with a place of
  its own on a view (every type but centre marks, centrelines, centre
  patterns and edge extensions) to the nearest point of its view's grid,
  an angle's arc to a radius of whole steps on the line from its corner
  through the click; a table (`hole_table`, `parts_list`, `bend_table`)
  and a `text` on the sheet (a `text` drawn in a view: its view's) to the
  sheet's grid. The answer: `{"at", "snapped": true, "grid": step}`, a
  dimension's with what it says of the dimension placed but no `spacing`:
  the grid takes the place of the spacing of the dimension before.
- `edit_drawing_annotation` with its `move`: the annotation's placing
  point (`mitcad_model_drawing::annotate::placing_point`: a dimension's
  line under its text, an ordinate's end, a leader's text, a table's place)
  to the grid point nearest where the drag takes it, a text note's or a
  text's place likewise. A leader that snaps to 45 degrees ([Leader
  angles](#leader-angles)) does so where it would, its text then moved
  along the leader to the grid's line across it (`angle` and `grid` in the
  answer; only `angle` where the leader would not keep its angle so). The
  answer's `move` is the drag that puts it there, with `snapped` and
  `grid`.
- `edit_drawing_view` with its `move`: the view's place to the nearest
  point of the sheet's grid; a view aligned with its parent only along its
  parent (its other coordinate as dragged: the command keeps it in line);
  a linked drawing view's place too. Answer: `{"move", "snapped",
  "grid"}`; a view that is not there is refused.
- `point` (instead of a `command`): `at` to the nearest point of the
  sheet's grid, or of the grid of `view` (a view or a linked drawing view:
  the same step through its `place`) when given; with `along` only that
  sheet coordinate snaps, the other stays as given. Answer: `{"at",
  "snapped": true, "grid": step}`. The application asks it for a Line's or
  an Arc's click (In the View Clicked: the grid of the view clicked first;
  On the Sheet: the sheet's), a break's side (the sheet's, `along` its
  Direction: Horizontal `x`, Vertical `y`), a detail circle's middle and
  edge (the sheet's), and a dragged label's or letter's anchor (the
  `drawing` query's `label_at` and `letter_at`; the sheet's).

While Snap to Grid is off or the query is `free`, the place as given with
`"snapped": false` (the spacing snap of dimensions and the leader's 45
degree snap still apply while Snap to Grid is off). Several selected items
dragged together are moved by one snap, the one of the item the drag
starts on: the application asks for that view's or annotation's `move`
and gives the answer's `move` to every `edit_drawing_view` and
`edit_drawing_annotation` of the selection (an annotation whose view moves
with the selection keeps its place on its view's grid and is not asked).
Tests: `core/model-tests/drawing-views/src/grid_snap_tests.rs` (a view
dragged lands its place on a 5 mm point, free and off as dragged; a
projected view snaps along its parent only and stays in line; a
dimension's line and text, and a note's text, land on the view's grid and
stay on it when the view is dragged onto the sheet's grid; a text on the
sheet snaps to the sheet's grid), the unit tests of `grid.rs`,
`tools/ui-drawing-snap-grid-test.sh`.

### `drawing`

| Query | Fields | Result |
|---|---|---|
| `drawing` | `drawing`, `sheet` (0), `geometry` (true), `title`, `cached` (false), `known_shading`, `shade_limit`, `cutting_paths` (false) | the drawing's settings and `sheets`; the sheet asked for drawn: its views' boxes, its annotations, `scale`, `warnings` and, with `geometry`, its `groups` and `pens` |

The `drawing` query gives the drawing's `sheets`, each with `name`,
`size`, `orientation`, `projection`, `width`, `height`, `title_block`,
`units`, `annotations`, `template` and `views` (each view's fields as the
view commands describe them: [Drawings in the
design](drawing-views.md#drawings-in-the-design) and the sections after
it). The sheet asked for is drawn: each view's `box` on the sheet (null
when it shows nothing), its `warnings`, or `error` (why it is not drawn:
`the body F9.b0 is gone` when nothing of its subject is left, `the
occurrence O3 is gone`, `its parent, view 2, is not drawn`, a kernel
failure) with `broken` and a 30 mm `box` about its place, so that it can
be picked and deleted; the sheet's `scale` (the first base view's) and
`warnings`; `title_fields`, `frame`, `title_box`, `title_block_layout` and
`revision_table_layout` ([`edit_drawing_title_block`](#edit_drawing_title_block)).
The drawing's settings: `decimals`, `text_height`, `standard`,
`decimal_separator`, `paper_units`, `label_height`, `center_pattern`,
`center_reach`, `letter_gap`, `sections_along_line`, `drag_box`, `grid`,
`snap_grid` ([Drawing settings](drawing-views.md#drawing-settings)),
and `extension_gap`, `line_widths`, `thin_width`, `thick_width`,
`extra_thick_width`, `widths`, `length_display`, `fraction_precision`,
`dimension_color` ([Drawing settings that annotations
follow](#drawing-settings-that-annotations-follow)); `revisions` and
`next_revision`; `datum_letters` (the letters of the model's and every
drawing's datum labels, what a frame can refer to).

**Annotations.** The sheet asked for has `annotations`: each view
annotation in its file form with `view`, `broken`, `shown`, `hidden`,
`label` (its words on one line: `40 ±0.1`, `Ø10 H7`, a note's lines
joined by ` / `, a datum's letter, a frame's cells joined by ` | `, a
symbol's or a table's words), `value` (a dimension's, mm or radians),
`measured` (a dimension's value as the sheet writes it without its own
texts; a hole callout's lines), `lines` (a hole callout's), `warning` (a
fit code out of range, a datum referred to that no label has, a parameter
a text names that the design lacks), `box` (on the sheet), or `error`;
then the sheet's text notes and symbols (`"type": "text"`, `text`, `at`,
`box`; `"type": "finish"`) and the lines, arcs, texts and hatches drawn
([Lines, arcs, texts, rectangles and
hatches](#lines-arcs-texts-rectangles-and-hatches)). A table's entry:
[Tables on drawing views](#tables-on-drawing-views). Views list their
annotations' ids and `sketch`. `model_items` lists the model's
annotations a view brings in ([The model's items in drawing
views](drawing-views.md#the-models-items-in-drawing-views)).
With its geometry the query lists the palette `annotation_colors`
([Colours, letters and hidden
annotations](#colours-letters-and-hidden-annotations)).

**Groups and pens.** With `geometry` the sheet asked for gives its
`groups` as the export writes them (`class`, `id`, `color`, `items`:
`{"line": [a, b], "pen"}`, `{"arc": {"center", "radius", "start",
"end"}, "pen"}`, `{"polyline": points, "closed", "pen"}`, `{"fill":
points}`, `{"shade": points, "from", "to", "colors"}` (a linear gradient:
`colors[0]` at `from`, `colors[1]` at `to`, sRGB 0–1), `{"text", "at",
"height", "width", "angle", "anchor"}` (`width`: how wide the layout
measures the text in sheet millimetres, Helvetica's advances as the PDF
writes it; the application paints it that wide), `{"image", "format",
"at", "size"}`) and `pens`, the writers' widths and dashes of the pens in
sheet millimetres (`{"thick": {"width": 0.35, "dashes": []},
"extra_thick": {"width": 0.7, …}, …}`; the application draws the sheet
with them): `thick`, `extra_thick`, `thin`, `hidden`, `hatch`, `chain`,
`frame`, `dashed_thick`, `dashed_extra_thick`, `chain_thick`,
`chain_extra_thick`, `phantom`, `phantom_thick`, `phantom_extra_thick`.
Groups: `view` (`id` `view-front`, … by its direction, `view-section`,
`view-detail`, else `view-V<id>`; each view drawn names the `group` of its
lines), `view-label`, `section-line`, `detail-circle`, the annotations'
(`dimension`, `center-mark`, `edge-extension`, `note`, `hole-callout`,
`datum`, `feature-control-frame`, `surface-finish`, `balloon`,
`weld-symbol`, `edge-break-symbol`, `hole-table`, `parts-list`,
`bend-table`, `sketch`, each `A<id>`; `model-annotation`, `M:<name>`;
`retrieved-dimension`), `frame`, `zones` ([A sheet's
zones](drawing-views.md#a-sheets-zones)), `title-block`, `revision-table`.
A group drawn faded on the screen has `alpha`, its opacity from 0 to 255
(128); left out, it is opaque. It is a line, an arc, a text or a hatch of
the sheet's own (`sketch`) on a locked layer, or beside a block or an
external reference edited in place in that sheet's paper space. Plots and
exports draw it as it is.

**Large sheets.** An asker that keeps the shaded areas it was sent (the
application) asks with two optional fields; the answer for others is
whole:

- `known_shading`: an object of view group ids, each with the `shade_key`
  of the shaded areas it holds of that group. Given (an empty object too),
  each group that starts with shaded areas (a shaded view's group: its
  areas under its lines) says `shade_key`, a 128-bit key of those areas'
  points and paints in hex, and `shade_count`, how many there are. A group
  whose key is the one held comes without them (`shades_kept: true`), its
  other items as they are. The key changes with anything that changes an
  area: the bodies' shapes, placements, explode, the view's direction,
  scale, place, breaks, detail circle, style and the bodies' colours. An
  annotation's edit, its undo and a style change of another view keep it.
- `shade_limit` (with `cached`): a sheet that would send more shaded areas
  than this (those not held) is not drawn: the answer says `uncached` with
  `shaded_areas`, their number, so that the application reads it in a job
  of its own, as a sheet the kernel has to project. Without
  `known_shading` there is no limit.

`geometry: false` answers the sheet without its items (an answer over the
MCP server's 8 MiB limit is refused, `response_too_large`). With `cached`
the sheet is drawn only from the projection cache: when a view of it would
need the kernel (a projection or a shading the cache does not have: a
model change, an undo, a drawing opened), the answer is the drawing with
its `sheets` listed but the one asked for not drawn (no `box`, `group`,
`scale` or `groups`), with `"uncached": true` and no `projections`; the
kernel is not asked. The application asks so first and draws such a sheet
in a job of its own. The query answers `projections` when its work asked
for a view's projection ([Drawings in the
design](drawing-views.md#drawings-in-the-design)). A cut sheet's answer:
[Cut sheets](manufacturing.md#cut-sheets) (`cutting_paths`: [Cutting a cut
sheet with a plasma
torch](manufacturing.md#cutting-a-cut-sheet-with-a-plasma-torch)).

Code: `DrawingQuery`, `drawing_json`, `groups_json_known`, `shade_runs`,
`unsent_shading`, `shade_key`, `pens_json`, `group_json`
(`core/model-api/src/drawings.rs`), `PlacedView::shading`
(`compose.rs`). Tests: `core/model-tests/drawing/src/stored_tests.rs`,
`core/model-tests/drawing-views` (`shaded_reuse_4558_tests.rs`: the areas
left out while held and through a balloon's move and its undo, sent again
with a new appearance and a moved view, no key without shading; a cached
sheet past its limit left to a job, drawn when held). The application's
side: `app/COMMANDS-2.md`, "Shaded assembly sheets kept responsive".

## Sheets and title blocks

### `edit_drawing_sheet`

| Command | Fields | Result |
|---|---|---|
| `edit_drawing_sheet` | `drawing`, `sheet` (0), and the fields to change: `name`, `size`, `orientation`, `scale` ([The sheet's own scale](drawing-views.md#the-sheets-own-scale)), `projection`, `title_block` (`title`, `number`, `author`, `date`, `properties`), `units`, `annotations`, `template` | `drawing`, `sheet`; undo step `Edit Sheet1 of Drawing1` |

The fields are the sheet's as `add_drawing` and `add_drawing_sheet` take
them ([Drawings in the design](drawing-views.md#drawings-in-the-design)):
`size` (`A4` … `A0`, `ANSI_A` … `ANSI_E`, or `{"width", "height"}` in mm,
each side 10 to 10 000 mm: [Drawing templates of one's
own](drawing-views.md#drawing-templates-and-revisions)),
`orientation` (`landscape`, `portrait`), `projection` (`third_angle`,
`first_angle`: a change turns the sheet's views, which are worked out
inside the command), `units` (a length unit symbol; `""` the design's),
`annotations` (`{"dimensions", "hole_table", "sketch_dimensions"}`, File ›
Export Drawing's automatic annotations), `template` (a built-in one's id,
`iso`, `ansi`, `blank`, a template's data as `drawing_templates` or
Import Template… gives it, or `""`/null for the simple title block:
[Drawing templates and
revisions](drawing-views.md#drawing-templates-and-revisions)). The
`title_block`'s `title`, `number` (the drawing number), `author` (`DRAWN
BY`) and `date`; `""` clears a field. Its `properties` are the values of
the template's own properties: an object of names and values, each name
given set, an empty value clearing it, the names not given kept; a name
refused by the template's check (below) is refused. `add_drawing_sheet`
takes the same, a new sheet starting with the last sheet's values.

```json
{"cmd": "edit_drawing_sheet", "drawing": "D1", "title_block": {"properties": {"Checked By": "JD"}}}
{"cmd": "edit_drawing_sheet", "drawing": "D1", "template": "blank"}
```

### `edit_drawing_title_block`

| Command | Fields | Result |
|---|---|---|
| `edit_drawing_title_block` | `drawing`, `sheet` (0), `title_block`: the whole block as a template has it (`width`, `height`, `lines`, `fields`, `images`, `projection_symbol`); `show_frame`, `show_title_block`, `zones` ([A sheet's zones](drawing-views.md#a-sheets-zones)) (as they are when left out); `revision_table` (its rows and columns, null for none; as it is when left out); `properties` (the template's own properties, replacing its list; as they are when left out) | `drawing`, `sheet`; undo step `Edit title block of Sheet1 of Drawing1`; nothing changed is no undo step |

It replaces the title block of the sheet's copy of its template; a sheet
of the simple title block gets a copy of the ISO template (`id` `custom`,
`name` `Custom`, without its size and projection method) around the block
given, which `save_drawing_template` can then save. Refused as a template
is (a field without a cell, an image that is none) and when the block with
the revision table's room does not fit in the sheet's frame. A sheet whose
template has no title block is refused unless the command puts the block
back (`Sheet1 of Drawing1 has no title block: its template Blank leaves
it out (show_title_block true puts it back)`). The template's title
block, its images, `show_frame` and `show_title_block`: [Drawing templates
of one's
own](drawing-views.md#drawing-templates-and-revisions).
The `drawing` query's drawn sheet gives what the editor edits: `frame`
(its corners), `title_box` (the block's corners on the sheet),
`title_block_layout` (the block; the ISO template's for the simple block)
and `revision_table_layout` (the table the editor starts from, the ISO
copy's for the simple block); a sheet's `template` gives its
`revision_table` (null for none) and `properties`.

**A field's alignment and label.** A template's field
(`title_block.fields[]`) has `align`: `left` (the default), `center` or
`right`: where the field's label and value sit across its cell (left: 1.5
mm off the cell's left edge; center: in the cell's middle; right: 1.5 mm
off its right edge; the `title-block` group's text items get the anchor
`start`, `middle` or `end`, so the sheet and every export draw them the
same), and `label_height`: the label's height of capitals, mm (2 when left
out; more than 0); the label stays 1.5 mm under the cell's top. Both are
left out of the file at their defaults.

**The template's own properties** (`properties`, left out while empty):
`[{"name": "Checked By", "default": "QA"}, {"name": "Customer"}]`
(`default` left out while empty). A field's `{Checked By}` shows the
sheet's value, else the template's default, else the component's property
of that name. Names are matched without their case and the spaces around
them. Refused (`check`): an empty name, one with a brace, two of one name,
a name a field fills in by itself (`TITLE_NAMES`: `title`, `name`,
`drawing`, `number`, `part_number`, `part_name`, `sheet_part_number` (these
two are kept in a template that had them), `description`, `author`, `date`,
`scale`, `sheet`, `sheet_number`, `sheets`, `size`, `units`,
`projection`, `revision`, `release`, `material`, `mass`) and a `param:`
name. `drawing_templates` lists them in a template's data;
`save_drawing_template` keeps them (not the sheet's values).

**The revision table** (`revision_table`): `{"rows": 4, "columns":
[{"heading": "REV", "width": 12}, {"heading": "DESCRIPTION"}, {"heading":
"DATE", "width": 24}, {"heading": "BY", "width": 28}]}`. `rows` 1 to 50.
`columns` is left out, or four entries for the revision's letter, its
description, its date and who made it, in that order: each `heading`
(written in the header row; empty writes none) and `width` (mm, more than
0 and at most 2000; left out, the default: 12, the rest, 24, 28). While
the description has no width it takes what the others leave of the title
block's width and the table spans the block; with a width the table is as
wide as its columns, its right edge on the block's, and a table wider than
the frame is refused by `fits` (`its revision table (… mm wide) does not
fit in its frame`). A table without `columns` draws REV 12 mm,
DESCRIPTION the rest, DATE 24 mm, BY 28 mm, and the file leaves the key
out. Long texts are made smaller, then cut. Refused by the template's
check: other than four columns, a width out of range. Given, a table
replaces the template's (or adds one to a template without), `null`
removes it; the block with the table's room (its rows and header, 5 mm
each) must still fit in the frame (`fits`); a refusal changes nothing.
Its `place`, above the block or in the frame's upper right corner, and
what a refusal says would fit: [The revision table's
place](#the-revision-tables-place).
Import Template… keeps a drawing's own headings and column widths when
upright lines cut its header row into four cells; `save_drawing_template`
writes the sheet's copy with its `revision_table` and `columns`, so a
drawing made from it draws them. The application: Edit Title Block's
**Revision table** check box with **Revision Rows** and **Columns…**
(app/COMMANDS.md, "Revision table in Edit Title Block"); Add Revision… on
a sheet whose template draws no table says so.

```json
{"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": {"width": 180, "height": 36,
  "fields": [{"label": "CHECKED BY", "text": "{Checked By}", "at": [0, 30], "size": [50, 6],
              "align": "center", "label_height": 1.8}]},
 "properties": [{"name": "Checked By", "default": "QA"}]}
{"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": {"width": 180, "height": 40},
 "revision_table": {"rows": 3, "columns": [{"heading": "REV.", "width": 15}, {"heading": "CHANGE"},
   {"heading": "DATE", "width": 30}, {"heading": "APPROVED", "width": 35}]}}
{"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": {"width": 180, "height": 40},
 "revision_table": null}
```

Code: `TemplateField`, `FieldAlign`, `TemplateProperty`, `TITLE_NAMES`,
`property_name_problem`, `RevisionLayout` (`core/model/src/drawing/template_def.rs`),
`TitleBlock::properties` (`core/model/src/drawing/def.rs`), `title_block`,
`field_x`, `revision_table` (`core/model-drawing/src/template.rs`),
`title_value` (`core/model-api/src/drawing_templates.rs`). Classes: the
model's. Tests: `core/model-tests/drawing/src/title_block_tests.rs` (a
block edited, undone and refused; the simple block edited into a template;
`a_fields_align_and_label_height_are_drawn_in_every_output`),
`core/model-tests/drawing/src/template_tests.rs`
(`a_templates_own_property_is_filled_in_per_sheet_and_kept_when_saved`),
`core/model-tests/drawing/src/revision_table_5159_tests.rs` (an imported
template without a table given one: drawn above the block on the sheet and
in the PDF, SVG, DXF and DWG files, kept in the design file, by Save as
Template… and a drawing made from it, removed and undone in one step;
headings and widths drawn, kept and refused; Import Template… keeping a
drawing's columns), `core/model-tests/drawing/src/blank_template_tests.rs`
(the options set and refused), the tests in
`core/model-drawing/src/template.rs` and `template_import.rs`,
`tools/ui-drawing-title-block-test.sh`.

## Drawing settings that annotations follow

Settings of a drawing and of its views that decide how annotations and
lines are written and drawn. The commands that set them,
`edit_drawing`, `add_drawing_view` and `edit_drawing_view`, are described
in [Drawing views](drawing-views.md); the [`drawing`](#drawing) query
answers each setting under its name.

**Line Widths.** `edit_drawing` takes `line_widths`: `iso_128` (0.18,
0.35, 0.7 mm; the default, left out of the file), `asme_y14_2` (0.3, 0.6,
1.2 mm: ASME Y14.2 gives the thin and the thick width, 0.3 and 0.6 mm; it
has no extra-thick width, so the 1.2 mm is MitCad's own, twice the thick
line, the step ISO 128's series takes) or `custom`, with
`thin_width`, `thick_width` and `extra_thick_width` (paper mm, 0.05 to 2,
refused in words outside; `null` ISO 128's; kept while another set is
chosen). One undo step (`Edit <drawing>`). The `drawing` query answers
`line_widths`, the three Custom widths and `widths` (the three it draws
with). Every pen of a width class takes its width (`Pen::width_in` with
`LineWidths`, from `DrawingDefaults::line_widths`): Thin, Hidden, Chain,
Phantom; Thick and Extra Thick with their dashed, long dash dotted and long
dash double dotted forms. Hatch (0.13) and Frame (0.5) keep theirs. The
sheet carries them (`Sheet::widths`, set by `SheetSetup::widths`): the
drawing query's `pens`, the SVG (and so print), the PDF, the DXF's layer
line weights (the nearest standard weight) and the DWG, and the details
smaller than the pen and the short edges measured by it
(`convention::simplified_with`). The drawing's `standard` does not change
them. A File › Export Drawing laid out without a stored drawing and a cut
sheet draw ISO 128's. A thread's crests and its end line take the body's
or the component's Edit Line pen, and an edge's (This Edge) where they lie
on it (the crest circle on a hole's mouth seen end on); the roots stay
thin. Code: `core/model-drawing/src/convention.rs` (`detail_size_with`,
`simplified_with`, `ThreadInput::pen_source`),
`core/model-drawing/src/sheet.rs` (`LineWidths`, `Pen::width_in`,
`Sheet::widths`), `svg.rs`, `pdf.rs`, `dxf.rs`, `compose.rs`;
`core/model/src/drawing/def.rs` (`LineWidthSet`,
`DrawingDefaults::line_widths`); `core/model-api/src/drawings.rs`
(`edit_drawing`, `pens_json`). Tests: `core/model-drawing/src/convention_tests.rs`
(the body's and the edge's pens on a fitting bore's crests, the SVG, PDF,
DXF and DWG writers);
`core/model-tests/drawing-views` (`line_widths_4683_tests`: ASME Y14.2 and
Custom on every pen, undo, refusals, the file).

**Extension Line Gap.** `edit_drawing` takes `extension_gap`: how far
every extension line stands off what it starts from, paper mm, 0 to 10
(`null`: 1; outside the range refused with `an extension line's gap is 0
to 10 mm`). It is stored in the drawing's `defaults` (left out while
unset) and listed by the `drawing` query as `extension_gap` (`null` while
unset). One undo step, as the other Drawing settings. Where it applies:
[Linear and ordinate dimensions](#linear-and-ordinate-dimensions)
(`DrawingDefaults::extension_gap`, `EXTENSION_GAP`, `MAX_EXTENSION_GAP`).

**Fractional lengths.** `edit_drawing` takes `length_display`: `decimal`
(the default, left out of the file), `fractional_inches` (`122 1/2"`) or
`feet_inches` (`10' 2 1/2"`), for every sheet whose Units are `in` or `ft`
(`drawing::Units::for_drawing`; a metric sheet stays decimal), and
`fraction_precision`: 2, 4, 8, 16, 32 or 64; `null` (and left out) is 64,
as the design's display (another number refused: `a fraction precision is
1/2, 1/4, 1/8, 1/16, 1/32 or 1/64 inch`). The `drawing` query answers both
(`fraction_precision` always a number); one undo step `Edit <drawing>`.
The formatter `mitcad_model::fractional_length_text(millimetres, display,
precision)` (`core/model/src/document/length_display.rs`) rounds to
1/`precision` inch (`FRACTION_PRECISIONS`) with the rules of the
application's `fractionalLengthText`: the fraction in lowest terms, feet
from a whole foot up (`1' 0"` for 11.999 in), the sign in front, `0"` for
what rounds to nothing; None for `decimal`. Every drawing text that writes
a length uses it: dimension values (linear, radius, diameter, ordinate,
arc length), Limits sizes, hole callouts and hole tables
(`drawing::Units::length`), and through them the sheet, print and every
export. A dimension's own display and alternate units: [A dimension's
value](#a-dimensions-value). Tests: the model's `length_display` unit
tests (the application's `fractionalTests` cases at 1/64, each precision,
signs, zero, the carry over an inch and a foot);
`core/model-tests/drawing/src/fractional_inches_5022_tests.rs` (the
settings saved and undone, the sheet and the PDF, DXF and DWG, a
dimension's own unit and alternate units, the scales chosen and typed).

**Architectural scales.** A view's `scale` (`add_drawing_view`,
`edit_drawing_view`, and `export_drawing`'s) takes `a" = b'`: `a` inches
on the sheet for `b` feet of the model, `a` a whole number, decimal,
fraction or mixed number (`3/4" = 1'`, `1 1/2" = 1'-0"`, `1-1/2" = 1'`,
`1" = 10'`), as the ratio `a / 12 b` (`3/4" = 1'` is 1:16, `5/8" = 1'`
1:19.2; `drawing::parse_architectural_scale`,
`drawing::ARCHITECTURAL_SCALES` the eleven offered). A view's scale given
so keeps its notation (`scale_notation` in the file, written `5/8" =
1'-0"`, the inches in lowest terms): the view's `scale_text` and
`automatic_scale` (a projected view or section after it), a detail's label
and the title block's SCALE (the simple one and a template's field) and the
sheet's `scale` write it, not `1:19.2`. Any other scale given after it (a
ratio, `parent`, `fit`) clears it; a notation that does not read as the
view's scale is not written. A linked view keeps the notation the same way
(`LinkedView::scale_notation` in the file): its `scale_text` writes it, as
do a detail's label drawn with it; at its own drawing's scale it writes
that view's notation, if any (`DrawingView::scale_notation`,
`DrawingSheet::scale_text`).

**Thread Symbols.** A view's flag `thread_symbols`
(`DrawingView::thread_symbols`, on when left out of the design file and
written only where it is off): on, the view draws its threads by ISO 6410
(`convention::with_threads_noted` in `evaluate_views`); off, the
convention is not applied, so the view keeps the kernel's lines: a
cosmetic thread's bore or shaft with its own outline, a modelled thread's
projected geometry. A cross-section and a Flat Pattern's blank never take
the convention. The threads' data (the `threads` query, dimensions and
Hole Callout on a thread, hole tables) does not depend on it, and no
warning of a thread whose face does not fit it comes from a view with the
flag off. `add_drawing_view` takes `thread_symbols` (bool); left out, a
new view starts with it off when it is isometric
(`DrawingSheet::isometric`: a base view along an isometric direction, a
view projected at a corner, a detail of one) or shaded
(`DrawingSheet::style`, its own or its parent's), on otherwise
(`DrawingSheet::thread_symbols_at_start`); it is worked out once, when the
view is added: a later style, orientation or parent edit leaves it as it
is. `edit_drawing_view` takes `thread_symbols` (bool): the view's own, its
parent, children and other views keep theirs; one undo step as any view
edit; refused for a linked view and a cut sheet's part as their other view
fields are. The `drawing` query lists each view's `thread_symbols`, and
for a drawn view `threaded`: whether it sees a thread its symbols draw
(one of its bodies' threads, not in a cross-section or a Flat Pattern's
blank), on or off; the view's panel offers the setting only then. An
export without a drawing (`export_drawing` with `options`) lays its views
out with it on. File › Print and the PDF, SVG, DXF and DWG exports draw
each view as the sheet does (`draw_sheet`). A cosmetic thread on a face
that does not fit it draws no thread and warns with both diameters ([A
thread whose face does not fit it, in a drawing
view](holes-machine-elements.md#a-thread-whose-face-does-not-fit-it)).

```json
{"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "iso", "at": [330, 220],
 "thread_symbols": true}
{"cmd": "edit_drawing_view", "drawing": "D1", "view": 4, "thread_symbols": false}
```

Code: `DrawingView::thread_symbols`, `DrawingSheet::thread_symbols_at_start`
(`core/model/src/drawing/def.rs`); `AddViewCommand`, `EditViewCommand`,
`add_view_command`, `edit_view_command`, `view_json`, `evaluate_views`
(`core/model-api/src/drawings.rs`). Tests:
`core/model-tests/drawing-views/src/thread_symbols_4690_tests.rs` (a
shaft's cosmetic and modelled thread; the unshaded front, an isometric
base view, a corner projected view, a shaded front, a view projected to
the right and a detail on one sheet: their starting choices, each turned
on and off alone with undo and redo, kept through style and orientation
edits, saved and opened again, a file without the flag drawing with it on,
a dimension on the thread with the symbols off, the SVG export).

## Bills of Materials

What a component is and how it enters a Bill of Materials, as the
`parts_list` query ([Purchased items of a
design](linked-designs.md#purchased-items-of-a-design)) and a
drawing's [parts list](#tables-on-drawing-views) take it, and the list of
sheet-metal parts ([`sheet_metal_list`](#sheet_metal_list))
(`core/model/src/document/bom_kind.rs`, `document/bom_structure.rs`,
`document/bom.rs`, `document/properties.rs`, `api/libraries.rs`,
`api/drawing_tables.rs`, `api/cut_sheets.rs`).

**Kind** is a computed component property (`Computed / Kind`, read-only,
never stored; [Properties](parameters.md#properties)): the component's
form and origin, worked out from its own bodies at the timeline marker.
Each body takes the first of these that holds:

| Kind | When |
|---|---|
| `Sheet part` | the body has a valid sheet state that belongs to its current shape (as the `sheet_state` query checks it); `Sheet metal` reads as it |
| `Build profile` | the component is a BUILD part that is a profile or cut to length |
| `Library part` | the component is a library part or a BUILD part |
| `Imported` | the body has no history: a base feature from an imported file (not the bodies of a design linked as a component) |
| `Solid` | any other body |

All bodies of one kind give the component that kind; bodies of different
kinds give `Mixed`. A component without bodies of its own (a subassembly)
is an `Assembly`; a library or BUILD part without them keeps its own kind.
`Convert to Sheet Metal` makes an imported body sheet metal, so it is then
a `Sheet part`. Kind is usable wherever properties are: a `parts_list`
query's `properties` column (`Kind`), a drawing parts list's column
(`Kind`, sortable as any column), `property_search` (`Kind = Sheet part`).
The `parts_list` query gives each row its `kind` (a row of one body of a
component of several says that body's kind) and takes `kind`: kinds
(`["Sheet part", "Imported"]`, any case; `Sheet metal` reads as `Sheet
part`): only rows of these; every kind when empty or left out. A kind that
is none is refused (`there is no kind Gadget; the kinds are Sheet part,
...`). A filtered answer adds `kinds`, the filter as read.

**BOM Structure** says how a component enters a Bill of Materials. It is
the property `Bill of Materials / BOM Structure` (text) and works as a
library's values do: worked out when asked for and never written to the
design file, `Purchased` for a library part that is not cut to length (a
BUILD part with a length is made from its stock), `Reference` for a
connector and its screws that are ordered mounted in their profile
([Connections](build.md#connections)), `Normal` otherwise. A
value the user sets with `set_property` in that set and key is stored and
overrides it; the property then shows `edited` with the worked-out value
as its `source_value` (its `source_of_value` `computed`). The property
gives the five `choices`; another value is refused (`BOM Structure is one
of Normal, Purchased, Phantom, Reference, Inseparable, not Maybe`), and
the set and key are written as here whatever their case.

| Structure | Structured view | Parts-only view | Drawing parts list |
|---|---|---|---|
| `Normal` | listed, numbered, counted; its children below it | listed when it has bodies of its own or nothing below it; its children as parts | listed and numbered |
| `Purchased` | one line item: its children are not listed | one item, its children not listed | at `parts` one item, its children not listed |
| `Phantom` | not listed: its children move up to its level, their quantities multiplied by its own | not listed; its children as parts | at `top` its children are rows at its level (numbered there); at `parts` its children are rows as any |
| `Reference` | listed without an item number, quantity 0, its children not listed; left out of the mass and volume | likewise | listed without a number, `REF` as its quantity; no balloon; at `parts` its children are not listed |
| `Inseparable` | listed with its children below it | one item, its children not listed | at `parts` one item, its children not listed |

The `parts_list` query gives each row its `bom_structure` and takes
`bom_structure` (structures, `["Purchased"]`, any case: only rows of
these; every one when empty or left out; one that is none refused: `there
is no BOM Structure Ghost; the structures are Normal, ...`; a filtered
answer adds `bom_structures`) and `view`: `list` (default: every
component), `structured` (as the assembly nests them) or `parts` (the
parts the design is made of); another is refused (`there is no view tree;
...`). A view's rows are those of the list (the same fields and
`properties` columns) for each component it lists, with `level` (1 right
below the design; deeper in the structured view), `item` (`2`, `2.1`;
null for a Reference), `quantity` (how many its parent holds in the
structured view, how many the whole design needs in the parts-only view; 0
for a Reference), `placed` (how many times it is placed there, a
Reference's too), `bom_structure`, and `mass` (kg; null while a body has
no material) and `volume` (mm³) of one: its own bodies and those of what
it holds, References left out. The design's own bodies are rows of their
own after its components. The answer adds `view` and `totals`: `quantity`
(the rows' quantities), `mass` and `volume` of the whole design,
References left out. The parts-only view lists the hardware to buy for
printable bearings too, each a numbered Purchased item. A drawing's parts
list and its balloons apply the structures as the table says: the row a
body's balloon takes is the one its structures give it (a Phantom's
child's own row at `top`, its Purchased or Inseparable ancestor's at
`parts`).

```json
[{"cmd": "set_property", "owner": "C2", "set": "Bill of Materials", "key": "BOM Structure", "value": "Phantom"},
 {"query": "parts_list", "view": "structured", "properties": ["BOM Structure"]},
 {"query": "parts_list", "view": "parts", "bom_structure": ["Purchased"]}]
```

**Grouping identical parts.** `{"query": "parts_list", "group_identical":
true}` (false when left out) combines equal measured parts. In the list
of every component: single-body components have component rows; root
bodies and the bodies of unstructured multi-body components have `body`
rows instead of also being counted as a component row. Explicit
feature-created, linked and library parts keep their component identity
(including multi-body parts and their separate purchased-item rows). So
does a component with a part number of its own (the row's `part_number`:
Identity › Part number, which Insert › Component from Web sets from the
file's name, or a library or BUILD part's): it is one row with `body` null
and its quantity by its placements, whatever its body count, so a
downloaded bearing of nine bodies is one bearing. A multi-body component
without a part number keeps a row per body. Bodyless component rows remain
available, and purchased items remain separate. Each row has
`group_names` for the source names and its summed `quantity`. Library,
supplier and requested `properties` columns come from the first source.
Grouping is a query only: it changes no saved state, body or undo item.
The model's internal component and library list and the BUILD cut list
keep their own contracts.

- **The key** uses the kernel's absolute volume, bounding-box dimensions
  along the component's own axes, face count and effective material ids.
  Volume and each dimension must differ by at most 1e-6, face counts and
  material ids must be equal; names, placement translations and feature
  ids are not key fields. Mirrored equal geometry matches. Failed,
  nonfinite or unsupported measurements do not group, and the first member
  anchors tolerance comparisons without rounded bins. Different materials
  inherited along different placement paths are kept separate. This
  measured key is the report's definition of equality; it is not a
  topological-identity or manufacturing-equivalence proof.
- Requested `Material` and `Computed/Material` columns show the row's
  effective physical material names, including materials inherited
  through its placement paths; they need no geometry-key measurements when
  grouping is off. Explicitly qualified user or library fields such as
  `Identity/Material` and `Library/Material`, and every other property
  column, keep their stored or library meaning. Bodyless component and
  purchased-item rows keep their own fields.
- **In the views** (`"view": "parts"` or `"structured"`): Parts only
  combines rows across the whole design (a part's key is its own bodies; a
  Purchased, Inseparable or Reference row that holds components is keyed
  with what it holds; a body of the design's own is keyed by itself and
  may join a component's row). Structured combines only siblings (rows
  under the same parent row); a row that holds components is keyed with
  what it holds and combines with such rows only, never with a part's;
  what it holds is listed once, below the row that stays. Rows of
  different BOM Structures are never combined (a Reference never with a
  counted row); unmeasured rows are combined with none. A combined row
  stays where its first member was, keeps that member's fields (name,
  properties, mass and volume of one) and sums `quantity` and `placed`.
  Items are numbered again in the grouped order (`1`, `2`, `2.1`; none for
  a Reference). `totals.quantity` sums the grouped rows; the design's
  `mass` and `volume` do not change. Every view row has `group_names`, the
  names of the rows it holds (its own first; just its own when nothing was
  combined), which the Bill of Materials window shows as the row's
  tooltip. The answer adds `group_identical`. Each placed library profile
  is a component of its own, so without grouping equal profiles are
  separate rows; grouped they are one, and a part made by hand to the same
  size and material joins them. The hardware to buy for printable bearings
  is not grouped (no shape).
- A drawing parts list's `table.group_identical`: [Tables on drawing
  views](#tables-on-drawing-views).

**Editing a row's owner.** Each `parts_list` row (every view) of one owner
has `owner`: its component's id (`C3`, shared by its occurrences) or, for
a body listed on its own, the body's (`F7.b0`); and `edit`:
`part_number`, `supplier` and, in `properties`, each column's key, each
the `{set, key}` to `set_property` with that owner (the set the owner
stores it in, its own sets first; else the set `Set/Key` names; else the
set the design keeps that key in; else `Identity`), or null for a value
worked out or a library's alone (`Computed`, `Library`, `Mass`,
`Designation`, `Version`…), which stays read-only. A row combining several
owners (Group identical parts, or equal library parts: [The parts
list](linked-designs.md#the-parts-list)) has `owners`, their count, and no
`edit`.
A component's own `Supplier` comes before its library's, which
`Library/Supplier` and `supplier_parts` keep. A body listed on its own has
its own `part_number`, `supplier` and property columns, a standing
`Identity/Part number` in `property_sets`, and a drawing's parts list's
body row reads them. The project's part numbering is in [Part
numbering](documents.md#part-numbering) (`bom_cell_target` in
`document/properties.rs`).
**Flat Pattern parts on cut sheets.** `add_cut_sheet_parts` with `"flat": true`
put the bodies' Flat Patterns on a cut sheet: [Flat Pattern parts, marks and
tears](manufacturing.md#flat-pattern-parts-marks-and-tears).

```json
[{"query": "parts_list", "properties": ["Kind"], "kind": ["Sheet part"]},
 {"query": "sheet_metal_list"},
 {"cmd": "add_cut_sheet", "flat": true,
  "bodies": [{"body": "F3.b0", "count": 1}, {"body": "F6.b0", "count": 2}]}]
```

The application's Bill of Materials window has the kind and structure
filters, the views, Group identical parts and a Sheet Metal tab
([app/COMMANDS.md](../../../../app/COMMANDS.md), *Cut List and Bill of
Materials kinds*, *BOM Structure and the Bill of Materials' views*).
Tests: `core/model-tests/sheet/src/bom_kind_tests.rs` (the kinds of
sheet-metal, imported, solid, mixed and subassembly components, as the
property, the rows and a search; the BOM Structure's default, an override,
a value refused, the filters; the Sheet Metal list of a two-part assembly,
one part placed twice; a cut sheet with two flat patterns, one seen from
its back, writing their developed outlines to DXF and SVG, a solid refused
and parts whose body is gone warned of),
`core/model-tests/build-frames/src/bom_kind_tests.rs` (a BUILD profile
Normal and a library cap Purchased, the user's choice over the library's),
`core/model-tests/drawing/src/bom_structure_tests.rs` (a small assembly
with one component of each structure: the structured and parts-only
views' rows, quantities, numbers, masses and totals, a structure changed;
a drawing's parts list at both levels and its balloons),
`core/model-tests/build-frames/src/bom_group_view_tests.rs` (four placed
library profiles, three equal, and an equal one made by hand: five rows in
the parts-only view, two grouped; the structured view combining siblings
only; a Reference kept apart), `core/model-tests/assembly/src/bom_edit_3538_tests.rs`,
`core/model-tests/links/src/bom_supplier_3538_tests.rs`,
`tools/ui-bom-kinds-test.sh`, `app.ui-windows-bom-kinds` and
`tools/ui-bom-edit-test.sh`.

### `sheet_metal_list`

| Query | Fields | Result |
|---|---|---|
| `sheet_metal_list` | none | `rows`: every sheet-metal body at the marker whose component the design places, in the order of the bodies' ids |

Each row: `body`, `name` (the body's), `component`, `component_name`,
`quantity` (how many times the design places its component), `thickness`
(mm), `material` (its material's name, or `No material`), `kerf` (its Sheet
Rules', mm; 0 for none), `width` and
`height` (the developed blank's box, mm), `area` (mm²) and `bends`, from
the body's Flat Pattern with its own settings and side, or a new
pattern's settings when it has none (`Document::developed_flat_pattern`);
a body whose Flat Pattern cannot be developed has no blank's values and
says why in `problem`, in words. It changes nothing. A Panelize with
`sheet_parts` makes its panels sheet parts listed here ([Panelize's Sheet
Parts](build.md#panelizes-sheet-parts)). The application's
Bill of Materials window shows it as its Sheet Parts tab.

## Exporting drawings with `model_export`

MCP's `model_export` does not refuse a field given at its schema's
default, or null, where the export does not take it: `labels` false
without `cut_sheet` (a drawing's PDF or SVG with `"labels": false`, as a
client that fills the schema's defaults sends it), `points` true without
`sketch`, and `on_bed` false, `center`, `drop` and `auto_orient` true,
`spacing` 5, `print_colors` and `print_textures` false, `effort` 100, `velocity` 1 for a format
that does not take them; such a field is not passed on (the export takes
the same default). A value that asks for something is refused: `labels`
true without `cut_sheet` (`labels is only accepted with cut_sheet`),
`points` false without `sketch`, a bed field other than its default for a
PDF. Code: `core/ffi/src/mcp.rs` (`export_plan`, `given_field`,
`EXPORT_DEFAULTS`). Tests: `core/mcp/src/export_plan_tests.rs`
(`core.mcp`; the plan is `mitcad_mcp::export_plan`),
`tools/cli/mcp-test.py` (`test_model_save_open_export_and_eof`: a
drawing's PDF with the defaults filled in, `labels` true refused).

## Drawn rectangles edited as one

A rectangle drawn with `add_drawing_annotation` `"type": "rectangle"`
(four `line`s, ids from the next free one on, in one undo step) ties its
four lines: each line's file form and `drawing` query entry carries
`"rectangle": <id>`, the id of its first side (the command's
`annotation`). The sides, in the order of their ids, run around from the
first corner, each starting where the one before ends. Lines drawn
alone, and four lines stored without the tie (a file that has none), have
no `rectangle` (left out of the file), and stay separate lines.

**Its corners.** `edit_drawing_annotation` with `annotation` any of its
sides and `"rectangle": [[x1, y1], [x2, y2]]`, its first and third
corner on the sheet (mm), draws all four sides anew along the sheet's
axes, from the first corner on as `add_drawing_annotation` does, each
keeping its id and pen, the tie kept; one undo step `Edit rectangle
<id> of <drawing>`, answered `{"drawing", "annotation", "annotations":
[its four ids]}`. Drawn in a view: a corner left where it is drawn now
keeps its reference, a moved one drops it; or `refs`, four picks or
nulls, one per corner (the corner each side starts at), checked as a
new rectangle's are. Refused in words: an item that is no side of a
rectangle ("only a rectangle drawn with the Rectangle tool takes its
corners"), a rectangle one of whose sides is gone or was edited alone
("the rectangle has lost a side: its lines are edited one by one"), two
corners on one side ("a rectangle has a width and a height: …"), other
fields than `refs` beside it, `refs` on the sheet or not four.

**Its sides.** `move` on each of the four (the sheet's selection drag,
one batch) moves the rectangle whole, the tie kept. A side given new
`points` alone becomes a line of its own (its `rectangle` dropped); pen
edits keep it. Copies (paste, Duplicate Sheet) tie their sides to the
copy of the first side; a side copied without it is a line of its own.
Prints and exports draw the sides as lines.

```json
{"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "rectangle",
 "points": [[20, 30], [60, 50]]}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3,
 "rectangle": [[20, 30], [80, 70]]}
```

A drawn circle (a whole arc) is edited by its `points`: the
application's centre grip sends [new centre, its point moved along, the
same], a quadrant grip [centre, the grip's place, the same]; it stays
whole.

Code: `core/model-api/src/drawing_annotations.rs`
(`add_sketch_rectangle`, `edit_sketch_rectangle`, `rectangle_corners`),
`core/model/src/drawing/annotate_def.rs` (`SketchItem::Line`'s
`rectangle`), `core/model/src/drawing/sheet_copy.rs` (`sketch_moved`).
Tests: `core/model-tests/drawing/src/drawn_rectangle_5357_tests.rs`
(mock kernel: a rectangle's corners set on its third side and on its
first, undone in one step, moved whole, saved and read, a duplicated
sheet's copy tied to its own first side, refusals; four lines drawn one
by one stay four lines; a circle's radius and centre set by the grips'
points). The application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#drawing-circle-and-rectangle-on-the-grid-a-rectangle-edited-as-one-a-circles-grips-mitcad5357).

## Bend edges seen on a circle

A Sheet Cut wrapped over a bend (Across Bends) meets the bend's round
faces in curves that are no circles: the kernel gives them as B-splines
(`CurveGeometry::Other`). Seen along the bend, such an edge is still a
piece of the bend's circle, and a drawing picks it as that circle, not as
the chord between its ends (`Seen::Line`): a Dimension on a bend's inside
arc reads the bend's radius whether the cut takes one end of the bend or
both.

- **An edge on a round face seen end on.** An edge that is no line and no
  circle, picked whole (no `point`), is the circle it lies on where the
  view sees it on one (`annotate::curve_seen_as_circle`): when it bounds a
  round face whose axis lies along the view's eye and its points all lie
  within 0.01 mm (the geometric tolerance of imports) of that
  face's circle in the view, it is that circle, seen end on, with the
  face's own radius and the face's axis as its centre, its arc going round
  as the edge does from its first point to its last (whole where it closes
  or turns a whole turn; one that turns back, as a hole's edge where it
  leaves through a round, runs once over the arc it covers). A Dimension's Auto on it is then the face's
  Radius (`R9` inside the bend, `R11` outside), its leader and arrow on the
  arc; its linear dimensions measure to the circle as to any arc.
- **Else its points fit a circle.** An edge on no such face is seen as the
  circle that fits its points best when they all lie within 0.01 mm of it
  in the view and go round it 0.1 radians (about 6 degrees) at least; a
  flatter curve would fit a very large circle without being round. Any
  other edge that is no line and no circle is picked by its chord.
- **Its points.** The points along each of a body's edges that are no lines
  and no circles are sampled by the kernel once, with the body's geometry
  for picks (`BodyGeometry::curve_points`, every 0.01 mm of deflection and
  0.1 radians of turn, `Kernel::edge_polylines`), in one call; an edge the
  kernel does not sample keeps its chord.
- **Where it applies.** After a section's cut (which keeps such an edge
  whole when one of its ends lies behind the plane) and before a detail's
  circle, which then takes the piece of the circle it draws. A point of the
  edge (its start or end) is picked where it is. Edges stored as lines and
  circles, and round faces seen from the side (`Seen::Axis`), are not
  touched by it; a view line style finds `Other` edges' lines by the
  points along them (`drawing_lines.rs`).
- **A round face that no circle bounds, seen end on.** A round face seen
  end on takes its arc from the widest circle bounding it; where its ends
  are all curves that are no circles (the bend cut at both ends), its arc
  is what the points along its edges cover round its axis in the view (all
  round but the widest gap between their angles), so the face, too, is its
  circle with its radius.

Code: `core/model-drawing/src/annotate.rs` (`curve_seen_as_circle`,
`ON_CIRCLE_TOLERANCE`, `BodyGeometry::curve_points`),
`core/model-drawing/src/convention.rs` (`fitted_circle`),
`core/model-api/src/drawing_annotations/curved_edges.rs` (`curve_points`,
`on_circle`, `seen_as_circle`, `arc_covered`),
`core/model-api/src/drawing_annotations.rs` (`seen_edge_as`,
`seen_round`'s end-on arc). Tests:
`core/model-drawing/src/annotate_curve_circle_5409_tests.rs` (an edge on a
round face seen along its axis is the face's quarter circle of radius 9,
either way round; a closed one its whole circle; seen from the side none; a
parabola and a nearly straight curve keep their chord; points on a circle
of no round face fit it),
`core/model-tests/drawing-views/src/bend_arc_5409_tests.rs` (mock kernel:
a bend's two curved edges read R9 by Auto and Radius, a click on the arc
sees a quarter circle of radius 9, the round face no circle bounds reads
R9; on a free-form face the edge keeps its chord), and
`tools/cli/drawing-bend-arc-radius-test.py` (`cli.drawing_bend_arc_radius`,
the real kernel: three U-channels with an inside radius of 9, cut across both bends by an S of two tangent R40 arcs at both ends, at
one end, and with a straight between the arcs; every bend edge reads R9
inside and R11 outside, and a click on each inside arc reads R9).

## A table's header place and style

A hole table's, a parts list's and a bend table's settings (`table` of
`add_drawing_annotation` and `edit_drawing_annotation`, beside
`column_formats` and `row_height`, [A table's columns and
rows](#a-tables-columns-and-rows)) take where the header row lies and how
the column headers are lettered, kept in the annotation's `table`, saved
with the drawing and given back in the `drawing` query's entry (`table`):

```json
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 7,
 "table": {"header_row": "bottom",
           "header_style": {"bold": true, "underline": true}}}
```

- **`header_row`**: `top` (the default, left out when saved) or
  `bottom`. On top the table hangs from its `place`, its upper left
  corner (its title's), as before. At the bottom the header is the
  table's lowest row and the body rows stand above it in their order,
  item 1 right over the header; `place` is the grid's lower left corner,
  so rows added grow the table upward and its bottom edge stays put (a
  bill of materials on a title block). The title stays above the top row.
  An edit that puts the header row on the other side moves `place` so
  that the grid's lower left corner stays where the sheet draws it
  (`tables::place_keeping_corner`, with the grid of the sheet as it is
  drawn before the edit; a table that cannot be drawn keeps its place);
  `at` or `move` in the same edit place it after that. A table added
  with `bottom` is placed by `at` as its lower left corner.
- **`header_style`**: `bold`, `italic`, `underline` (each false by
  default and left out; all false: left out as a whole), for every header
  cell of the table. What is given changes (`{"bold": true}` keeps the
  others); another key is refused.
- **Drawn.** The headers' texts carry their face on the sheet
  (`sheet::Item::Text`'s `face`, `TextFace`; the `drawing` query's text
  items `bold` and `italic` when set, their `width` the bold letters'):
  Helvetica-Bold's advances measure a bold header (`text_width_in`), so
  an Auto column fits it and a column of its own wraps it at its bold
  width; `check_fit`'s least width (a `W` and the padding) is the same in
  both. An underlined header has a thin line under each of its lines, as
  wide as its letters and aligned with them (a tenth of an em under the
  baseline), so every writer keeps it.
- **Exports.** SVG: `font-weight="bold"`, `font-style="italic"`. PDF:
  the standard Helvetica-Bold (`/F5`), Helvetica-Oblique (`/F6`) and
  Helvetica-BoldOblique (`/F7`) beside `/F1`, named only when used; a
  bold text's East Asian letters are filled and outlined (their fonts have
  no bold face every reader has), italic ones stay upright. DXF and DWG:
  a text style per face, `Bold` (`arialbd.ttf`), `Italic` (`ariali.ttf`),
  `BoldItalic` (`arialbi.ttf`), listed only when used
  (`mitcad_dxf::TextStyle::of_text`, `Text::face`); a full-width text
  keeps its script's style.
- **Unchanged** without the keys: the header on top, `place` the upper
  left corner, regular header texts; a design saved without them reads
  and writes the same.

Code: `core/model-leaves/src/drawing/tables_def.rs` (`HeaderRow`,
`HeaderStyle`, `TableSettings::header_row`, `header_style`),
`core/model-drawing/src/tables.rs` (`TableData::header_row`,
`header_style`, `header_face`, `row_tops`, `table_edges`,
`place_keeping_corner`, `lay_out_table`), `sheet.rs` (`TextFace`,
`Group::styled_text`, `text_width_in`), `svg.rs`, `pdf.rs`, `dxf.rs`,
`core/dxf/src/fonts.rs`, `core/model-api/src/drawing_tables.rs`
(`TableEdit`, `HeaderStyleEdit`), `drawing_annotations.rs`
(`drawn_table_edges` in the edit path). Tests:
`core/model-tests/drawing/src/table_header_5247_tests.rs` (mock kernel:
a bill of materials switched to a bottom header keeps its lower left
corner, its header the lowest row with item 1 over it, growing upward
when a component is added and the view updated from the model, moved,
switched back, a table added with a bottom header, undo and redo, saved
and read again; Bold, Italic and Underline on the sheet, an Auto column
fitting its bold header, the SVG, PDF and DXF exports alone and
together, plain again saved without the key), `pdf::tests`
(`bold_and_italic_texts_take_helvetica_s_faces`), `fonts::tests`
(`bold_and_italic_latin_texts_take_a_style_of_their_face`). The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#a-drawing-tables-header-row-and-header-style-mitcad5247).

## A drawing table without a title

A hole table's, a bend table's and a bill of materials' `table.title`
(`add_drawing_annotation`, `edit_drawing_annotation`):

- left out, or set to `null`: the table's own title, `HOLES (mm)`,
  `BENDS (mm)` (the drawing's unit) or `BILL OF MATERIALS`;
- `""` (an empty text, or only spaces): **no title**. The sheet draws
  no title text over the table and keeps no room for one, and the SVG,
  PDF and DXF exports write none. The file keeps it as `"title": ""`;
- any other text: trimmed and drawn over the table.

A table's `place` is its title's upper left corner, and the grid's when
it has no title. An edit that clears the title moves `place` down by the
title's height and the gap under it (5.5 mm at the drawing's 3.5 mm
letters, scaled with the table's own letters), and one that sets a
title again on a table without one moves it back up, so the grid stays
where it is on the sheet. A table added with `"title": ""` is placed by
its grid's upper left corner. With `header_row` `"bottom"` (the section
above) `place` is the grid's lower left corner, so clearing or setting the
title moves nothing: the title only stands over the grid, or is not
drawn. An edit that sets `header_row` and the title together places the
table by the title it has after the edit. Designs saved before keep no
`title` and draw as they did.

The `drawing` query's entry of a table gives `shown_title` (the title
the sheet draws, empty when it has none) and `default_title` (the
table's own); the table's panel shows `shown_title` in its Title field.

```json
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 6,
 "table": {"title": ""}}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 6,
 "table": {"title": null}}
```

Code: `core/model-api/src/drawing_tables.rs` (`TableEdit::apply`,
`own_title`), `core/model-drawing/src/tables.rs` (`title_room`,
`lay_out_table`, `table_edges`), `core/model-leaves/src/drawing/tables_def.rs`
(`TableSettings::has_title`), `core/model-api/src/drawing_annotations.rs`
(the place kept on an edit, `title_entry`). Tests:
`core/model-tests/drawing/src/table_title_5427_tests.rs` (mock kernel: a
bill of materials' title cleared, spaces only, typed, `null`; the grid
kept, undone and redone, saved and read; SVG, PDF and DXF without the
title; a design without `title` unchanged; a table added without a
title; a hole table), `tables::tests::a_table_without_a_title_starts_its_grid_at_its_place`,
`cli.drawing_bend_table_title` (a bend table through OCCT) and the UI
test `tools/ui-drawing-table-columns-test.sh`. The application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#a-drawing-tables-title-field-mitcad5427).

## Linear dimensions aligned to an edge

Part of [Annotations on drawing views](#annotations-on-drawing-views). A linear
dimension's `along` takes two more values, `parallel_to_edge` and
`perpendicular_to_edge`, with a reference edge kept in the annotation as
`reference`: a straight edge of the same view, picked whole (a
`ViewPick` without `point`, `along`, `crossing`, `drawn` or `extreme`),
that need not be one of its two picks. Its value is the distance between
its two picks projected onto the edge's direction as the view shows it
(`parallel_to_edge`) or onto the edge's normal in the view
(`perpendicular_to_edge`); its dimension line runs that way and its
extension lines square to it, as a horizontal one's run along the view's
x. The edge is found again by its topological name on every draw, so the
direction follows the model and the view's rotation (such a dimension
has no `turn` of its own). A reference edge that is gone, curved or seen
end on leaves the dimension broken in words ("its reference edge is not
found: …", "the reference edge is not straight: …", "the reference edge
is seen end on: …").

```json
{"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
 "picks": [[150, 165], [190, 140]], "along": "parallel_to_edge",
 "reference": {"body": "F2.b0", "edge": "E{F2:side(c5[c4,c6])|F2:end}"}, "at": [200, 180]}
{"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
 "picks": [[150, 165], [190, 140]], "along": "perpendicular_to_edge",
 "reference": [160, 152], "at": [200, 180]}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 4, "along": "perpendicular_to_edge"}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 4, "along": "parallel_to_edge",
 "reference": [160, 152]}
```

- `add_drawing_annotation`: `reference` is a pick or a sheet point `[x,
  y]` on the edge (found as `drawing_pick` with `"want": "line"` finds
  it). Refused in words: no straight edge at the point ("no straight
  edge there to set the direction: …"), a curved or end-on edge, an edge
  direction without `reference` ("a dimension parallel or perpendicular
  to an edge needs that edge: …"), `reference` with another direction
  ("only a dimension parallel or perpendicular to an edge keeps a
  reference edge"), and an ordinate along either ("an ordinate dimension
  measures along the view's x or y"). A baseline or chain series with
  them gives each of its dimensions the edge. On a view from an angle
  they are refused as horizontal and vertical ones are.
- `edit_drawing_annotation`: `along` set to `horizontal`, `vertical` or
  `aligned` drops the reference edge; switched between the two edge
  directions it keeps it; `reference` gives a new one. Re-attached to
  another type, the dimension drops it.
- `drawing_snap` of such an `add_drawing_annotation` (its placing
  preview) answers `along` and the `direction` it measures along, and the
  value it will write (`label`, `value`).
- The `drawing` query lists `along` and `reference` with the annotation's
  other fields. Files without them read as before; the reference edge
  follows occurrence paths, renamed bodies, copied sheets and designs as
  the picks do (`ViewAnnotation::all_picks_mut`).

Code: `core/model/src/drawing/annotate_def.rs` (`Along::ParallelToEdge`,
`Along::PerpendicularToEdge`, `ViewAnnotation::reference`,
`check_reference`), `core/model-drawing/src/annotate.rs` (`linear_axes`,
`reference_direction`, `seen_with_reference`: the edge as the view sees
it after the two picks), `core/model-api/src/drawing_annotations.rs`
(`reference_pick`, `reference_seen`, `with_reference`). Tests:
`core/model-drawing/src/edge_direction_5429_tests.rs` (values and
directions at 30°, the dimension line along its direction, a turned
view, a missing or curved edge, the file form and its checks) and
`core/model-tests/drawing-views/src/edge_direction_5429_tests.rs` (mock
kernel: two points and a beveled edge at 30°, the preview, the bevel made
steeper and the view turned, Direction switched, refusals, saved and
read, the edge gone: broken in words). The application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#dimension-parallel-to-edge-and-perpendicular-to-edge-mitcad5429).

## Text styles and custom tables on drawings

**Styles.** A text's `style` is an object of
`bold`, `italic` and `underline`, each `true` or left out; all left out
(`{}`) is Normal, and a Normal style is left out of the file, so every
design and template before reads, draws and writes as it did. It
applies to the whole text, label, value or cell. It is kept on:

- a **text** on the sheet (`add_drawing_annotation` `"type": "text"`
  without `view`) and a text in a view (with `view`): `style`;
- a **note** (`"type": "note"`, its leader's text): `style`;
- a **title block field** of a template (`title_block.fields[]` of
  `edit_drawing_title_block`, `add_drawing`'s `template`,
  `save_drawing_template`): `style` for its value, `label_style` for its
  label;
- a **custom table's cell** (below).

`add_drawing_annotation` takes `style`; `edit_drawing_annotation` takes
`style` as a whole (`null`: Normal), one undo step (`Edit note 4 of
Drawing1`). Anything else given a style is refused (`only a note, a text,
a title block field or a table's cell has a style of its own`), a surface
finish symbol too.

How it is drawn: **Bold** and **Italic** are the font's faces. The
`drawing` query's text items carry `"bold": true` and `"italic": true`
(left out when regular) and their `width` measured in that face
(Helvetica Bold's widths for bold; italic is as wide as upright); the
PDF writes the Latin runs in Helvetica-Bold, Helvetica-Oblique or
Helvetica-BoldOblique (`/F5`, `/F6`, `/F7`, added only when used), the
SVG `font-weight="bold"` and `font-style="italic"`, the DXF and the DWG
a text style of the face (`Bold`: `arialbd.ttf`, `Italic`: `ariali.ttf`,
`BoldItalic`: `arialbi.ttf`; a text with Hangul, kana or ideographs keeps
its script's style). **Underline** is a thin line (`thin` pen) under each
line of the text, Helvetica's underline position (0.1 em) below its
baseline, as long as the text is wide in its face: a line item of the
text's group, so the sheet, the print and every export draw the same
line. A note's shoulder is as long as its lines in their face. These are
the faces and the underline a table's `header_style` draws ([A table's
header place and style](#a-tables-header-place-and-style)); a bold
text's East Asian letters are outlined in the PDF as a header's are.

**Custom tables.** `"type": "custom_table"` adds a table filled by hand
on a sheet (`sheet`, `at`: its upper left corner, mm; `height`: its
cells' letters, the drawing's when left out). Without `custom_table` it
has 2 rows and 2 columns of empty cells, 40 mm wide and 8 mm high;
`custom_table` gives the whole table in its file form:

```json
{"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "custom_table",
 "at": [30, 150],
 "custom_table": {"columns": [{"width": 50}, {"width": 25, "align": "right"}],
                  "rows": [{"height": 8, "cells": [{"text": "LENGTH", "style": {"bold": true}},
                                                     {"text": "120"}]},
                           {"height": 8, "cells": [{"text": "WIDTH"}, {"text": "45.5"}]}]}}
```

A column has its `width` (mm on the sheet, up to 1500) and `align`
(`left`, the default, `center`, `right`); a row its `height` and one cell
per column; a cell its `text` (lines split at `\n`, up to 2000
characters), its own `align` (its column's when left out) and its
`style`. A table has 1 to 200 rows and columns. It is a text note of its
sheet with a `table` (as a surface finish symbol of the sheet is one): it
moves by `move` and `at` (`Move table 7 of Drawing1`), takes `height`,
copies, pastes and deletes as a note does; a `text` or a `style` of its
own is refused.

`edit_drawing_annotation`'s `custom_table_edit` changes it in one undo
step: first at most one of `insert_row`, `insert_column` (the new row's
or column's index: before the one there, the count adds one after the
last; it takes its neighbour's height, or width and alignment, its cells
empty), `remove_row` or `remove_column` (the last row and the last column
stay); then `columns` (`[{"index", "width", "align"}]`), `rows`
(`[{"index", "height"}]`) and `cells` (`[{"row", "column", "text",
"align", "style"}]`, `align` `null`: the column's, `style` `null`:
Normal), by the indices after the change. The undo labels say what
changed: `Add a row to table 7 of Drawing1`, `Remove a column of …`,
`Edit table 7 of Drawing1`. Refused in words: two changes of rows or
columns at once, a cell, row or column the table has not, a width or a
height that is no length.

```json
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 7,
 "custom_table_edit": {"insert_row": 2, "rows": [{"index": 2, "height": 10}],
                       "cells": [{"row": 2, "column": 0, "text": "HEIGHT"}]}}
```

Laid out (`custom-table` group, `A<id>`): its border and its cells' lines
in the drawing's thin line; each cell's lines stacked as a note's (1.6
times the text height apart), their block in the middle of the row,
1.5 mm off the cell's left or right edge or in its middle; a text keeps
the table's text height and runs over a cell too narrow for it until its
column is widened. The `drawing` query's entry has `type`
`custom_table`, the stored `table`, `label` (its first texts), `columns`
(the column indices as texts) and `grid` (`x`: the columns' borders left
to right, `y`: the rows' borders top to bottom, `top`, `bottom`), which a
drag of a column's or a row's border takes.

Code: `core/model-leaves/src/drawing/text_style.rs` (`TextStyle`),
`core/model-leaves/src/drawing/custom_table_def.rs` (`CustomTable`,
`TableChange`, `CellEdit`), `SheetNote::style`, `SheetNote::table`,
`ViewAnnotation::style`, `SketchItem::Text`'s `style`,
`TemplateField::style` and `label_style`;
`core/model-drawing/src/sheet.rs` (`TextFace`, `face_of`,
`Group::text_in_style`, `style_texts`, `text_width_in`),
`custom_table.rs` (`lay_out`, `edges`, `cell_at`), `pdf.rs`
(`LATIN_FACES`), `svg.rs`, `dxf.rs`; `core/dxf/src/fonts.rs`
(`TextStyle::of_text`), `core/dxf/src/types.rs` (`TextFace`);
`core/model-api/src/drawing_annotations.rs`
(`CustomTableEdit`). Tests:
`core/model-drawing/src/text_style_5430_tests.rs` (the underline's
place on every anchor and angle, bold widths, a leader note's and a
sheet text's style, the PDF's fonts, the SVG's attributes, the DXF's and
the DWG's text styles, the reporter's table laid out),
`core/model-leaves/src/drawing/custom_table_def.rs` and `text_style.rs` (rows
and columns added and removed, a cell's own alignment, the file form),
`core/model-tests/drawing/src/text_style_5430_tests.rs` (a text's and a
title block field's styles drawn, edited, undone, saved and read, refused
on a line, exported to PDF, SVG and DXF; the reporter's 2 x 2 table built,
grown and shrunk, sized, filled, right-aligned and bold, moved, refusals,
saved and read, exported). The application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#drawing-bold-italic-underline-and-custom-table-mitcad5430).

## Pages of the Notebook on drawings

A page of the design's [Notebook](app-and-agents.md#notebook), or one
section of it, stands in a frame on a sheet. The sheet keeps which page it
is and the frame; the words are read from the page on every draw, so the
sheet follows the page, the values and the pictures it shows. It is saved
with the drawing and is in the print and in the PDF, SVG, DXF and DWG files.
A page can be placed on an Assembly Instructions drawing too, where it stays
on its page like the user's own texts.

- **Placed** with `add_drawing_annotation`: `type` `notebook_page`, `sheet`,
  `at` (the frame's upper left corner) and `notebook_page`: `page` (`N1`),
  `section` (a heading's words; left out: the whole page) and `size` (the
  frame's `[width, height]`, 10 to 10000 mm a side; left out: 90 by 60). It
  takes `height`, `style` and `color` as a text does, and no view, picks or
  `text`.
- **Changed** with `edit_drawing_annotation`: `notebook_page` with what
  changes (`"section": null` shows the whole page; another `page` is shown
  whole unless its section is given too), and `move`, `at`, `height`,
  `style` and the colors as for a text. Each is one undo step. The words are
  changed on the page.
- **A section** is a heading with what is under it, down to the next heading
  of its level or a higher one. It keeps its heading when the page's edit
  words that anew. A heading that is not there, or is there twice, is
  refused, and marked on a sheet that already shows it.
- **Drawn** in the drawing's font at the text's height: headings larger and
  bold, links as their names, to-dos with boxes (a question mark while to
  check, ticked when done), values as they are now, and tables, code blocks,
  note boxes and pictures. Lines are broken at the frame's width.
- **What does not fit** the frame's height is left out from the first line
  that does not, and never silently: the entry has `overflows: true` and
  `warning`, and the sheet's `warnings` name the page. The application marks
  it on the sheet; print and exports have no mark.

The `drawing` query's entry has `type` `notebook_page`, `label`, `box` (the
frame) and `notebook_page` with `page`, `section`, `size`, `name` and the
page's `headings`. Pasted into another design a page is refused, since that
design has another Notebook; a drawing copied there keeps the frame with a
warning.

Through MCP the words of a page on a sheet come only while the user has
approved all that it shows ([What an agent reads](app-and-agents.md#notebook));
else the entry says `"content": "pending"`, and an export of that drawing is
refused.

```json
{"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
 "type": "notebook_page", "at": [20, 250],
 "notebook_page": {"page": "N1", "section": "Load test", "size": [120, 80]}}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 5,
 "notebook_page": {"section": null, "size": [120, 160]}}
```

Code: `core/model/src/drawing/notebook_page_def.rs`,
`core/model/src/notebook/sections.rs`,
`core/model-drawing/src/notebook_page.rs` (the layout),
`core/model-api/src/drawing_annotations/notebook_page.rs`,
`app/drawings/DrawingNotebookPage.cpp`. Tests:
`core/model-tests/drawing/src/notebook_page_tests.rs`.

## A dimension's hidden end

A dimension may hide one of its ends (ISO 129-1, ASME Y14.5: a
diameter whose other side lies outside a detail view or past a half
section's axis). The end hidden has neither its arrow nor its extension
line; the dimension line runs from the other end's arrow to the value
and 2 mm past it (under ASME, past the value's break); its value is the
whole measure (Ø80, not 40). The end shown keeps its arrow's side
([Arrows inside or outside](#arrows-inside-or-outside)), the Extension
Line Gap and the ASME layout as both would.

- **`hide_end`**: `"first"` or `"second"`, by the picks' order, kept in
  the file (left out: both shown, as in designs saved before). A radius
  seen from the side has its axis's end first and the rim's second; a
  diameter seen from the side the rim against its `across` first; a
  diameter of a circle seen end on the end away from its value first. A
  diameter seen end on with its first end hidden runs its line from the
  rim on the value's side through the centre and 2 mm past it; with its
  second end hidden it keeps its line to the value as its leader, or,
  with its value inside the circle, stops 2 mm past the centre.
- Taken by a linear dimension (horizontal, vertical or aligned), a
  diameter (seen end on or from the side) and a radius seen from the side;
  anything else refuses it (`only a linear or a diameter dimension, or a
  radius seen from the side, hides one of its ends`), a radius of a
  circle seen end on too (it has one end only). `add_drawing_annotation`
  takes it; `edit_drawing_annotation` sets it, `null` shows both ends
  again, one undo step (`Edit dimension 3 of Drawing1`). A dimension
  re-attached as another type that takes none drops it.
- The `drawing` query's entry of such a dimension gives `end_names`: its
  first and its second end as the sheet shows them, `top` and `bottom` on
  an upright line, `left` and `right` on a level one (within about a
  tenth of a degree), else `first` and `second`; the application's Ends
  choice names them so.

A radius seen from the side (a circle seen edge on, a round face's
outline) runs from the axis to the rim on the half its placing click
lies on, above or below the axis as the view shows it (`at` of
`add_drawing_annotation` and `edit_drawing_annotation`, and
`drawing_snap`'s preview). A drag of its value across the axis (`move`)
takes it to the other half, its value where the drag left it. The file
keeps the half as `other_half: true` when it is the half against the
circle's `across` (left out: the half it was always drawn on). An arc
seen from the side keeps its radius on the half it reaches farther,
whatever the click, unless it reaches about as far (within 1 % of its
radius) into both: then the click's half. A side-on diameter, an end-on
radius and the dimensions without these fields are placed and drawn as
before.

```json
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3,
 "hide_end": "first"}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3,
 "hide_end": null}
```

Code: `core/model-drawing/src/annotate.rs` (`dimension_line`,
`shown_end`, `half_line_end`, `diameter_half_end_on`, `end_names`,
`side_on`, `radius_way`, `half_at`, `flip_half`, `placed_at`, `moved`),
`core/model/src/drawing/annotate_def.rs` (`hide_end`, `DimensionEnd`,
`other_half`, `takes_hide_end`), `core/model-api/src/drawing_annotations.rs`
(the commands, `end_names` in the entry). Tests:
`core/model-drawing/src/annotate_hide_end_5481_tests.rs` (each type with
each end hidden, ISO and ASME, arrows inside and outside; the end-on
diameter; the refusals), `core/model-drawing/src/annotate_radius_half_5481_tests.rs`
(a groove's wall in a detail at 2:1: the half by click and by drag, kept
in the file; arcs seen from the side; a side-on diameter unchanged),
`core/model-tests/drawing/src/hide_end_5481_tests.rs` (the commands, the
undo step, saving and opening, the refusals, a side-on radius placed and
dragged across the axis).
The application: [app/COMMANDS.md](../../../../app/COMMANDS.md#a-dimensions-ends-in-the-drawing-panel-and-its-menu-mitcad5481).

## A long table split into blocks

A hole table's, a parts list's and a bend table's settings (`table` of
`add_drawing_annotation` and `edit_drawing_annotation`, beside
`header_row` and `header_style`) take how a long table is split into
**blocks** drawn side by side, kept in the annotation's
`table`, saved with the drawing and given back in the `drawing` query's
entry (`table`):

```json
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 7,
 "table": {"split_rows": 50, "repeat_header": true, "split_side": "left",
           "split_gap": 0}}
```

- **`split_rows`**: after this many body rows the table continues in a
  new block; a whole number, 1 or more. Left out (or set to `null`): not
  split, one block. A table whose body rows fit in one block is drawn as
  one that is not split.
- **`repeat_header`**: whether every block has the header row: `true` by
  default (left out when saved); `false`: only the first block has it.
- **`split_side`**: `left` (the default, left out when saved: a table
  docked at the sheet's right side) or `right`: the side each next block
  goes, from the block before it.
- **`split_gap`**: the gap between the blocks, mm on the paper, from 0 to
  1500; 0 by default (left out when saved; `null` sets it back): the
  blocks share their border line.
- **Drawn.** The grid is worked out once over all the rows, so every
  block has the same column widths (a column's Auto width fits its
  widest cell in any block) and each row keeps its height. The body rows
  are cut into blocks of `split_rows`, the last one holding what is left;
  each block is a grid of its own with its header row when
  `repeat_header` is on (the first block always). The first block stays
  at `place`; each next one goes beside the one before it to
  `split_side`, `split_gap` apart. With `header_row` `top` every block
  hangs from the first block's top; with `bottom` every block stands on
  its bottom line, its rows growing upward. The title is drawn once, over
  the first block. The item numbers, the sort, the balloons and the Build
  tab's bill of materials do not change: blocks only lay out the same
  rows. The sheet, File › Export Drawing's PDF, SVG and DXF draw the same
  group.
- **Entry.** The `drawing` query's `grid` stays the first block's (`x`,
  `top`, `bottom`); a table drawn in more than one block also gives
  `grid.blocks`, each block's `x`, `top` and `bottom`, the first block's
  first, so that the sheet can drag a column's border in any block (the
  width is the column's in every block). An edit of `header_row` keeps
  the first block's lower left corner (`tables::place_keeping_corner`).
- **Checked.** `split_rows` of 0 and a gap that is negative, over 1500
  mm or not a number are refused in words. Without the keys the table is
  drawn exactly as before, and a design saved without them reads and
  writes the same.

Code: `core/model-leaves/src/drawing/tables_def.rs` (`SplitSide`, `TableSplit`,
`TableSettings::split_rows`, `repeat_header`, `split_side`,
`split_gap`, `split`, `check_split`), `core/model-drawing/src/tables.rs`
(`TableData::split`, `blocks`, `block_edges`, `table_block_edges`,
`table_edges`, `lay_out_table`), `core/model-api/src/drawing_tables.rs`
(`TableEdit`), `drawing_annotations.rs` (`grid_entry`). Tests:
`core/model-tests/drawing/src/table_split_5522_tests.rs` (mock kernel: a
30-row list split after 10 in three blocks with their headers to the
left, a gap, Right, Repeat Header off, Header Row Bottom, the reporter's
84 rows split after 50 at the sheet's top right staying on the sheet, a
column width in every block, the header row switched, undo and redo,
saved and read again, refusals, a design without the keys unchanged)
and `tables::tests::a_split_table_is_drawn_in_blocks_side_by_side` (the
layout alone, and the check of a hole table's, a parts list's and a bend
table's split). The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#a-drawing-tables-split-after-rows-mitcad5522).

## Docked tables

A hole table, a parts list (Bill of Materials) and a bend table (every
type `is_table` names), an inspection table and a parameter table snap onto the sheet's frame and title block while
they are dragged, and a table dropped there stays docked: flush there as
its rows and columns change.

- **The outlines.** The frame's inner rectangle (the template's margins,
  `SheetTemplate::frame`), the table inside it: its four corners and four
  sides. The title block with its revision table's full room
  (`title_box` up to `title_room`, so that a later revision overlaps
  nothing), the table outside it: its top (`top`, the table's bottom on
  it), its left side (`left`, the table's right side on it), its upper
  left corner (`upper_left`, the table's lower left corner on it), the
  corner where its top meets the frame's right side (`upper_right`, the
  table's lower right corner there) and where its left side meets the
  frame's bottom (`lower_left`, the table's lower right corner there). A
  template that draws no frame or no title block (`show_frame`,
  `show_title_block`; Blank draws neither) gives that outline no target;
  a sheet without a template has the simple frame and title block.
- **The table's box** is what the sheet draws of it on the sheet, its
  title and its grid, at its current size (`table_dock::table_box`; a
  hole table's tags and origin on its view are left out). The `drawing`
  query's entry gives it as `table_box` (`[[x, y], [x, y]]`, sheet mm).
- **`drawing_snap`** of an `edit_drawing_annotation` with its `move` on a
  table: where the drag puts the box within 3 mm (`table_dock::REACH`) of
  a corner (both its sides within reach), the nearest such corner, else
  of a side, the nearest such side: the answer `{"move", "snapped": true,
  "dock": {"outline": "frame" | "title_block", "at": …}}` puts the box
  flush there. A box that would then overlap the title block (the frame's
  lower right corner while the block is drawn), or that lies beside a
  side rather than along it, does not snap to it. This snap goes before
  Snap to Grid; out of every outline's reach the grid's snap (or none)
  as before. `free` (Shift or Alt) skips both; `together` (several
  selected items dragged by one snap) keeps to the grid.
- **The dock** is kept in the table's settings (`table.dock`, `{"outline",
  "at"}`; `at` one of `upper_left`, `upper_right`, `lower_left`,
  `lower_right`, `top`, `bottom`, `left`, `right`; the title block takes
  only `top`, `left`, `upper_left`, `upper_right` and `lower_left`, the
  others refused in words). `edit_drawing_annotation`'s `table.dock` sets
  it (`null` sets the table free where it is drawn); a `move` or an `at`
  without it leaves the table free (a drag dropped off every snap), each
  starting from where the sheet draws the table. A drag dropped on a
  snap is one step named as a move (`Move parts list 1 of Drawing1`):
  the application gives the answer's `move` and `{"table": {"dock": …}}`.
- **Drawn.** Whenever the sheet is drawn, a docked table's place is
  worked out from its dock and its box as it is then
  (`table_dock::docked_place`): along a side the table keeps its place's
  other coordinate. So a table on the frame's upper right corner keeps
  that corner when a column or a row is added, one on the title block's
  top grows upward (with its header on top too), and a docked table
  follows a change of the sheet's size or template. The entry's
  `table.place` is the place it is drawn at; the stored `place` is not
  rewritten. An outline the sheet no longer draws leaves the table at its
  stored place, the dock kept.
- **Unchanged:** a table without `dock` (every design saved before:
  read and written as before), Snap to Grid of views, texts and
  annotations, a table's drag where no outline is within reach, the
  exports apart from where a docked table stands.

```json
{"query": "drawing_snap", "command": {"cmd": "edit_drawing_annotation",
  "drawing": "D1", "annotation": 1, "move": [58.5, 166]}}
→ {"move": [60, 167], "snapped": true,
   "dock": {"outline": "frame", "at": "upper_right"}}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
 "move": [60, 167], "table": {"dock": {"outline": "frame", "at": "upper_right"}}}
```

Code: `core/model-leaves/src/drawing/tables_def.rs` (`TableDock`, `DockOutline`,
`DockSpot`, `TableSettings::dock`), `core/model-drawing/src/table_dock.rs`
(`Outlines`, `table_box`, `shift`, `docked_place`, `snap`),
`core/model-api/src/drawing_annotations/table_dock.rs` (`drawn_place`,
`drawn_table_place`, `snap_table_drag`), `drawing_spacing.rs`
(`snap_moved`), `drawing_tables.rs` (`TableEdit::dock`). Tests: the unit
tests of `table_dock.rs` and
`core/model-tests/drawing/src/table_dock_5473_tests.rs` (mock kernel: a
Bill of Materials on an ISO and an ANSI sheet docked on the frame's upper
right corner and on the title block's top, flush after a column and a
component are added, free after a drag off every snap and as dropped
with Shift, undone, saved and read again; a hole table and a bend table
docked and flush as their columns change; a Blank sheet snapping
nothing; a dock the title block has no side of refused). The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#drawing-tables-docked-to-the-frame-and-the-title-block-mitcad5473).

## Annotations of what is drawn on the sheet

The lines, arcs and circles drawn on a sheet (its sketch
items, a rectangle's four sides, a circle an arc of a whole turn) are
picked, snapped to and dimensioned as a view's edges are. Such an
annotation belongs to the sheet, not to a view.

**Picks.** A drawn pick is `{"item": <id>}` (the line, arc or circle
whole) or `{"item": <id>, "point": "start" | "end" | "center"}` (a
line's or an arc's end, a circle's or an arc's center; a line's
`center` is its middle). A circle has no ends.

**`drawing_pick` with `"view": 0`** answers on what is drawn on the
sheet (`pick` and `tangent` are refused there):

```json
{"query": "drawing_pick", "drawing": "D1", "sheet": 0, "view": 0,
 "at": [60, 40.4], "want": "dimension"}
```

answers `{"view": 0, "pick": {"item": 1}, "seen": "line", "at": [60, 40],
"items": [...], "drawn": "line", "drawn_item": "line"}`, with `alone`
(and `next`, the words of what comes after) for the Dimension tool's
Auto. A point within reach (an end, a center) is taken before the curve
it is on, where `want` takes points; `"want": "point"` takes a circle's
center by its rim. `drawn` says what was found: `end`, `middle`,
`center`, `line`, `arc` or `circle`. Nothing in reach: `"pick": null`.

With `"want": "snap"` it answers the point a tool's click snaps to:
ends and corners, a line's middle, a circle's or an arc's center and
quadrants (`end`, `middle`, `center`, `quadrant`), where two drawn
curves cross or one crosses a view's visible edge (`intersection`), else
the nearest point on a curve (`nearest`). `"except": [<ids>]` leaves the
items out (the ones being dragged).

**`add_drawing_annotation`** without a `view` (or with `"view": 0`), on a
`sheet`, of the type `dimension`, `linear`, `angle`, `radius`,
`diameter`, `center_mark` or `centerline`, takes drawn picks, or sheet
points `[x, y]` found as `drawing_pick` finds them:

```json
{"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
 "type": "dimension", "picks": [{"item": 1}], "at": [60, 30]}
```

- `dimension` (Auto): one line, its length (kept as its two ends); one
  arc, its radius; one circle, its diameter; two crossing lines, their
  angle; otherwise the distance between the two picks. `along`
  (`horizontal`, `vertical`, `aligned`) as for a view's dimensions; by
  default the place `at` chooses it.
- `angle` needs two lines that are not parallel; `radius`, `diameter` and
  `center_mark` a circle or an arc (its center pick counts); `centerline`
  two parallel lines or two circles.
- Refused in words: nothing drawn at a point ("nothing drawn on the sheet
  there: …"), a drawn pick together with a view's pick, a point alone,
  picks that make no such annotation.
- The undo label: `Add dimension <id> to <drawing>`.

**`edit_drawing_annotation`** of one takes `picks`, `color`, `along`,
the value's format and tolerance, `line_offset`, `text_offset`,
`height`, `at`, `shift`, `supplementary` and the dimension's own fields
of a view's dimension; others are refused in words ("… has a value's
format, a tolerance, a height, a color and a place only").

**Following.** The annotation is laid out from its items each time: a
line's ends moved, a rectangle's corner dragged or a circle's radius
changed change it. Deleting an item deletes the annotations that pick
it; copying annotations without the items they pick is refused; a
copied sheet or pasted items carry them with fresh ids. The sheet's
entry in the `drawing` query lists it with `"view": null`, its `drawn`
picks, `value`, `label` and `box`; an item gone leaves it `broken` with
the error in words.

File form: the sheet's `drawn_annotations`, each `{"drawn": [<drawn
picks>], "annotation": {<a view annotation without picks>}}`; files
without it read as before.

Code: `core/model/src/drawing/drawn_def.rs` (`DrawnPick`, `DrawnShape`,
`DrawnAnnotation`), `core/model-api/src/drawing_annotations/sheet_drawn.rs`
(`pick_drawn`, `snap_drawn`, `chosen`, `add_drawn_annotation`,
`edit_drawn_annotation`, `lay_out_drawn`). Tests:
`core/model-tests/drawing/src/sheet_drawn_5553_tests.rs`. The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#drawings-annotations-of-what-is-drawn-on-the-sheet-mitcad5553).

## Table formats kept in the sheet template

A sheet template keeps, besides its frame, title block and revision
table, the format a new table of each kind starts with on its sheets:
`table_formats`, keyed `parts_list` (a Bill of
Materials), `hole_table`, `bend_table`, `inspection_table` ([Inspection
balloons and tables](#inspection-balloons-and-tables)) and
`parameter_table` ([Parameter tables on
drawings](#parameter-tables-on-drawings)). A format is a table's
settings (`table` of the `drawing` query's annotation) without `place`,
with `height` (its letters', paper mm; the drawing's when left out):
the columns and their order, `sort`, `descending`, `title`,
`column_formats`, `row_height`, `header_row`, `header_style`,
`split_rows`, `repeat_header`, `split_side`, `split_gap`, a bill of
materials' `levels` and `group_identical`, a hole table's `tags` and
`origin`, and its `dock` when the table was docked (a free table's place
is not kept). Left out of a template while it has none, so older
template files read and write as before; a format with a `place`, an
unknown field or settings its kind refuses makes the template invalid
(`its hole_table format: …`). A Custom Table holds cells, not a format,
and has none.

```json
{"table_formats": {"parts_list": {
  "columns": ["description", "item", "quantity", "name"],
  "column_formats": {"quantity": {"align": "center", "header": "QTD"},
                     "description": {"width": 50, "header": "DESCRIÇÃO"}},
  "row_height": 8, "header_row": "bottom", "header_style": {"bold": true},
  "dock": {"outline": "title_block", "at": "top"}, "height": 3}}}
```

| Command | Fields | Result |
|---|---|---|
| `save_drawing_table_format` | `drawing`, `annotation` (a Bill of Materials, a Hole Table, a Bend Table, an Inspection Table or a Parameter Table) | `drawing`, `sheet`, `type`, `format`; the table's format kept for its kind in its sheet's copy of its template (a sheet of the simple title block takes a copy of the ISO template first, as `edit_drawing_title_block` does), replacing the kind's format; undo step `Save table format to template of Sheet1 of Drawing1` |
| `apply_drawing_table_format` | `drawing`, `annotation` | `drawing`, `annotation`; the table takes the template's format for its kind, every setting and its letters' height (a column format the template lacks cleared), its rows from its own view; it keeps its place, its header row put on the other side keeping its grid's lower left corner as Header Row does, and is docked only when the format is; undo step `Apply template format to Bill of Materials 3 of Drawing1`. Refused when the sheet's template keeps no format for its kind ("the sheet's template keeps no format for a Bill of Materials: …") |

```json
{"cmd": "save_drawing_table_format", "drawing": "D1", "annotation": 3}
{"cmd": "apply_drawing_table_format", "drawing": "D1", "annotation": 1}
```

- **New tables.** `add_drawing_annotation` of a `parts_list`,
  `hole_table` or `bend_table` on a sheet whose template keeps a format
  for its kind starts the table with it, placed `at` (a docked format's
  place worked out from its dock), with the format's `height` unless
  `height` is given; its `table` settings then change what they give
  (the tools send only the options changed from their defaults, so
  Rows, Group identical parts, Origin and Tags left alone keep the
  format's). A format whose widths or row height its letters do not fit
  is refused ("the sheet template's format for a parts list does not
  fit its text: …"). A property column the design lacks shows empty
  cells.
- **The template.** `save_drawing_template` writes the formats with the
  rest of the sheet's template; `drawing_templates` lists them; a
  template chosen in `add_drawing`, `add_drawing_sheet` or
  `edit_drawing_sheet` brings them. The `drawing` query's sheet
  `template` gives `table_formats` (`{}` for none).
  `edit_drawing_title_block` takes `table_formats`, replacing them (`{}`
  for none), as they are when left out.
- **Unchanged.** Tables already on a sheet keep their settings when its
  template's formats change or another template is chosen, until
  `apply_drawing_table_format`. The built-in ISO, ANSI and Blank
  templates keep no formats.

Code: `core/model/src/drawing/template_def.rs` (`TableFormat`,
`TableFormats`), `core/model-api/src/drawing_table_formats.rs`,
`TableEdit::whole` (`drawing_tables.rs`), `add_drawing_annotation`'s
table start (`drawing_annotations.rs`). Tests:
`core/model-tests/drawing/src/template_table_formats_5676_tests.rs`. The
application: [app/COMMANDS.md](../../../../app/COMMANDS.md#drawings-table-formats-kept-in-the-sheet-template-mitcad5676).

## Notes on sheet geometry, snapping drags

A note and a balloon point at what is drawn on a sheet too, as the
dimensions, center marks and centerlines of
[Annotations of what is drawn on the sheet](#annotations-of-what-is-drawn-on-the-sheet)
do.

**`add_drawing_annotation`** without a `view`, on a `sheet`, of the type
`note` or `balloon`, takes one drawn pick or sheet point: a point (a
line's or an arc's end, a circle's center) or a line, an arc or a circle
whole. Its arrow goes on the point, or on a line's middle; `at` is
where the note's text or the balloon's circle goes.

```json
{"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
 "type": "note", "picks": [{"item": 3, "point": "end"}], "at": [25, 85],
 "text": "CHECK"}
```

- A note takes its `text` (needed) and its `style`; a balloon takes its
  number as its `text`. A balloon given none gets the sheet's next
  number: one more than the highest of the sheet's parts lists' rows and
  its other balloons on what is drawn. A blank number is refused.
- Refused in words: two picks ("a note's arrow points at one line,
  circle or point drawn on the sheet"), a letter, a frame, a finish, a
  weld, a terminator, an edge break or a tolerance ("a note of what is
  drawn on the sheet has its text, a height and a place only").
- The undo labels: `Add note 10 to D1`, `Add balloon 11 to D1`.
- The sheet's entry in the `drawing` query lists it with `"view": null`,
  its `drawn` pick, `text` and `label`.

**`edit_drawing_annotation`** of one takes `text` (a balloon's number),
a note's `style`, `height`, `at`, `move`, `text_offset`, `picks`
(re-attached, its arrow then on its new pick's point nearest its text)
and `slide`: the arrow slides along the drawn line, arc or circle it
points at, its text or circle staying (`at` and `tip_along` set as a
view's leader's). A slide on a point, or past a line's end, changes
nothing and answers its `warning` (`the arrow is on a point and cannot
slide`). Others are refused in words ("… has its text, a height, a place
and its arrow's place only"). The undo label of a move or a slide:
`Move note 10 of D1`.

The note or balloon follows what it points at: a rectangle's corner
dragged takes its arrow along, its text keeping its offset from it.

**`drawing_snap` of a drag** (`edit_drawing_annotation` with `move`) of
an annotation of what is drawn on the sheet snaps as a view's
annotation's does ([`drawing_snap`](#drawing_snap)), on the sheet at 1:1,
the box beyond which a dimension is placed that of the drawn items it
picks (a rectangle's side with the whole rectangle):

- a linear, angle, radius or diameter dimension to the spacing of the
  dimension of its family placed by hand last in the drawing, a view's
  or one of what is drawn (the higher id), and to multiples of it:
  `{"move", "snapped": true, "spacing", "multiple", "from"}`; while Snap
  to Grid is on, to the sheet's grid instead (`"grid": step`); with its
  `preview` (`group` and `box`) where it goes;
- a note's leader to multiples of 45 degrees (`"angle"`), its text on
  the grid's line across it while Snap to Grid is on;
- a balloon's circle to the sheet's grid while it is on, with its
  `preview`;
- `"free": true`: as dragged.

A new dimension's placing click (`drawing_snap` of an
`add_drawing_annotation` without a view) snaps to the same spacing when
Snap to Grid is off and the click is not free.

Code: `core/model-api/src/drawing_annotations/sheet_drawn.rs`
(`chosen`, `next_balloon_number`, `snap_moved_drawn`, `spacing_before`),
`core/model/src/drawing/drawn_def.rs` (`DRAWN_KINDS`, `drawn_leader`).
Tests: `core/model-tests/drawing/src/sheet_drawn_5682_tests.rs`. The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#drawings-notes-balloons-texts-and-tables-on-what-is-drawn-on-the-sheet-mitcad5682).

## Notes on sketch geometry

A note's pick (`a`, only a note's) may name a sketch's curve
or point instead of a body or a datum: construction geometry too, of a
planar or a 3D sketch.

| Field | Meaning |
|---|---|
| `sketch` | the sketch, its feature's uid (`"F3"`): a `sketch` or a `spatial_sketch` |
| `curve` / `point` | one of its curves (`"c4"`) or points (`"p2"`) |
| `occurrence` | the occurrence that places the sketch's component, as for a body |
| `along` | where on the curve the arrow points: the share of the way along the curve's parameter from its start (0) to its end (1; a closed circle once round from its start); its middle when left out. None for a point |
| `gone` | `true` once its curve or point was deleted (below); left out otherwise. Set by the model only |

```json
{"cmd": "add_annotation", "a": {"sketch": "F1", "curve": "c3"},
 "at": [20, 31, 0], "text": "Bar length less both clearances"}
→ {"name": "Note1", "kind": "note"}
{"query": "annotations"}
→ [{"name": "Note1", "kind": "note",
    "a": {"sketch": "F1", "curve": "c3", "along": 0.75},
    "features": ["F1"], "drawing": {"arrows": [{"tip": [20, 30, 0], …}], …}, …}]
```

- **The click becomes the place along the curve.** `add_annotation`'s
  and `edit_annotation`'s `at` (in the sketch's component's coordinates,
  as a body pick's) is turned into the `along` of the curve's point
  nearest it and not kept as `at` (an `at` with a sketch pick in a file is
  refused: *a note on a sketch's curve keeps its place along the curve,
  not a point*). An edit with `at` alone moves the arrow along the same
  curve; with a new `a`, onto another one. The preview (`"preview":
  true`) does the same.
- **Where the sketch solves it.** The arrow is worked out every time from
  the sketch as its last evaluation solved it (`Document::sketch_entity_curve`,
  `SpatialSketchOutput::entity_curve`), placed by its occurrence: it
  stays on the curve as the sketch's dimensions, their parameters and its
  drags change it. The `annotations` query's cache key holds the solved
  curve, so the note is laid out again when it changes.
- **Only a note's own pick.** A dimension, a datum label, a feature
  control frame, a hole callout and a material or process note on sketch
  geometry, a sketch pick as `b` or as a plane's pick are refused: *only a
  note points at a sketch's curve or point*. A sketch pick names one curve
  or point and nothing of a body or a datum (*a sketch pick is a sketch
  with one curve (c<n>) or point (p<n>), without a body or a datum*); a
  point has no `along` (*a sketch's point has no place along it*); `along`
  is from 0 to 1. A curve or point the sketch does not have is refused
  when added (*the sketch has no such curve for the note to point at*).
- **Nothing in the sketch.** Adding, editing and deleting the note
  change no sketch: no constraint, no dimension, no curve, no profile.
- **Shown with its sketch.** `features` holds the sketch
  (`MeasurePick::features`); the entry has `geometry_hidden: true` while
  the sketch is not shown (`Document::feature_shown`: its light bulb, or
  hidden by default while a feature uses it), its own `visible` kept.
- **Rolled back and broken.** With the timeline marker before the sketch
  the note is `rolled_back`, no warning. Its curve or point deleted by an
  edit of the sketch, the model marks the pick `gone` in that edit
  (`DocState::mark_gone_sketch_picks`), and the note is broken (*the
  sketch's curve the note points at was deleted*) for good, also when a
  later curve takes the deleted one's id; undoing the deletion brings the
  pick back. A file read keeps `gone` as written.

Code: `core/model/src/document/annotations.rs` (`MeasurePick::sketch`,
`curve`, `point`, `along`, `gone`, `check_sketch`,
`mark_gone_sketch_picks`), `core/model-api/src/annotation_sketch_picks.rs`
(`sketch_pick_curve`, `sketch_measured`, `placed_sketch_pick`,
`along_of`, `point_along`), `core/model-api/src/analysis.rs` (`pick_key`,
`measure_picks_now`). Tests: `core/model-tests/analysis/src/annotation_tests.rs`
(`notes_point_at_their_picks`,
`a_note_on_a_sketchs_construction_line_stays_on_it_as_the_parameters_change`,
`a_note_on_deleted_sketch_geometry_stays_broken_until_undone`,
`a_note_on_a_placed_3d_sketchs_curve_follows_its_occurrence`). The
application: [app/COMMANDS.md](../../../../app/COMMANDS.md#notes-on-sketch-geometry).

## Snap to Grid for views and arrows

[`drawing_snap`](#drawing_snap) answers two more commands, so that the
application shows where a click or a drag lands before it runs the
command:

- **A new view's placing click**: an `add_drawing_view` with its `at`
  (Base View, Flat Pattern View, a projected, an auxiliary, a section or
  a detail view). The view is worked out exactly as the command works it
  out (the same function, `define_added_view`, which the
  `drawing_view_preview` query shares), with `on_grid` unless `free`,
  and nothing is stored. Answer: `place` (the view's place: on the
  sheet's grid while the drawing's Snap to Grid is on, an aligned view's
  along its parent only, in line with it), `box` (`[[x0, y0], [x1, y1]]`,
  its box on the sheet as the drawing's `box` then has it), `at` (the
  box's middle), `snapped` (whether the grid took part; false while Snap
  to Grid is off, with `free` and for a revolved cross-section, which
  stays on its line) and, when snapped, `grid` (the step, mm). The
  command with the same fields and `"on_grid": true` stores the view at
  that `place` with that `box`. The view is projected as the command
  projects it; the projection is kept in the drawing's projection cache,
  so the click's command reuses it. A command without `at` is refused
  (*drawing_snap snaps a placing click: the command has no `at`*), and so
  is anything the command itself refuses.
- **A viewing arrow's drag**: an `edit_drawing_view` with its
  `arrow_move` (`{"end", "by"}`: a section's arrow, or an auxiliary
  view's viewing arrow, moved along its leg). While Snap to Grid is on
  and it is not `free`, `by` becomes the nearest whole number of grid
  steps (a drag of less than half a step moves it by 0). Answer:
  `{"arrow_move": {"end", "by"}, "snapped", "grid"}`; while Snap to Grid
  is off or `free`, `by` as given and `"snapped": false`. A view the
  drawing does not have is refused (*… has no view N*), as is a `by` that
  is not a number. `move` takes precedence when both are given.

Code: `core/model-api/src/drawings.rs` (`define_added_view`,
`view_landing_json`), `core/model-api/src/drawing_spacing.rs`
(`snap_arrow_moved`). Tests:
`core/model-tests/drawing-views/src/grid_place_5970_tests.rs`
(`a_new_views_placing_click_is_answered_where_the_command_puts_it`,
`a_projected_views_landing_stays_in_line_with_its_parent`). The application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#snap-to-grid-while-a-view-is-placed-and-for-viewing-arrows-mitcad5970).

## Drawing sketches

A view can hold parametric sketches of its own (`"sketches"` of the
view in the file, each `{"id", "name", "turn", "off", "entities",
"constraints", "dimensions", "links", "pens", "hidden", "hatches"}`).
A drawing sketch keeps the sketch solver's curves, constraints and
dimensions in **true size**: a 10 mm line is 10 in the sketch at every
view scale, and the view's map (scale, position, the view's turn) is
applied once when it is drawn. Line widths and hatch spacing are paper
millimetres. Nothing of a drawing sketch drives the design.

```json
{"cmd": "add_drawing_sketch", "drawing": "Drawing1", "view": 1, "project": true}
{"cmd": "edit_drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 1, "edits": [{"op": "line", "points": [[40, 50], [60, 50]]}, {"op": "dimension_at", "at": [[50, 50]], "value": "10 mm"}]}
{"cmd": "delete_drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 1}
{"query": "drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 1}
```

- `add_drawing_sketch` adds an empty sketch (`name` optional, `Sketch1`,
  `Sketch2`, … by default) and answers its `sketch` id. With
  `"project": true` the lines, circles and arcs the view draws are
  projected into it as linked reference curves (at most 400); on a model
  space view those of its 2D drafting ([Drawing sketches on a model space
  view](#drawing-sketches-on-a-model-space-view)).
- `edit_drawing_sketch` applies `edits` in order, solves the sketch and
  is one undo step; it is refused as a whole, in words, when the sketch
  no longer solves, when a new constraint contradicts the others or
  when it only repeats what they already hold. `name` renames,
  `shown` hides or shows the whole sketch on the sheet (its eye).
- `delete_drawing_sketch` removes it.

Points of the edits are sheet points (mm) where they are clicked, or a
point of the sketch by its id (`"p3"`). The edits (`"op"`):

- `line {points, construction}`, `circle {center, through}`,
  `arc {center, start, end}` (counter-clockwise), `rectangle {corners}`
  (four lines held horizontal and vertical);
- `project {at | pick | drafted}`: the view's edge a click at `at` picks
  (or a `pick` as the view's annotations take it; `drafted` on a model
  space view only) as a linked reference curve, a circle or an arc seen edge
  on as the straight line the view draws:
  fixed, never moved by hand, and refreshed from its edge each time the
  sketch is edited or drawn, so it follows view moves, turns and design
  updates. An edge the view no longer sees leaves the curve where it was
  and the query's `warnings` say so. An edge projected before is not
  projected again: the answer names its curve and points in `reused`
  instead of `entities`;
- `constraint {constraint}` and `dimension {dimension, value, driven,
  text}` in the sketch solver's own form; `constrain {kind, at}` (a kind
  of `coincident`, `horizontal`, `vertical`, `parallel`, `perpendicular`,
  `collinear`, `tangent`, `equal`, `concentric`) and `dimension_at {at,
  value, text}` (one line its length, a circle its diameter, an arc its
  radius, two points or a point and a line their distance, two lines
  their distance when parallel, else their angle) on what the clicks
  pick;
- `set_value {dimension, value}`: a driving value, a number (mm, or
  degrees for an angle) or text evaluated with the design's parameters,
  tables and units (`"0.5 in"`, `"width / 2"`, `"INDEX(Sizes.Long; 1)"`).
  It follows their values, and a renamed parameter, table or column is
  renamed in it in the same undo step; a component copied with its
  drawings brings them along, and the copy uses the names they have there
  ([Parameters in drawings'
  texts](parameters.md#parameters-in-drawings-texts), "Copied");
- `move {point, to}`: a point dragged, the sketch solved from there;
- `delete {items | at}`: items by id (`"p1"`, `"c2"`, a constraint's id,
  `"h1"` for a hatch) or what a click at `at` picks: the nearest point
  within 2 mm on the paper, else the nearest curve within 3 mm, else the
  hatch whose hatched area the click lies in (not in a hole of it; of
  several, the one added last). What depends on them goes with them;
- `pen {curves | at, width, pattern}`: Line Weight (`thin`, `thick`,
  `extra_thick`) and Line Type (`continuous`, `dashed`, `chain`,
  `phantom`, `dotted`, `dash_dotted`), each only where given. On a
  sketch curve the sketch keeps it; on a projected curve it is the
  view's own style of that edge, so it stays local to the view;
- `hide {curves | at, hidden}`: a sketch curve left out of the sheet
  while it stays a reference for constraints and a boundary of hatches
  (without `hidden` it toggles). This is not the view's Hidden Edges and
  not construction; projected curves are refused;
- `construction {curves | at, construction}`: construction curves are
  not drawn and bound no hatch;
- `hatch {at, angle, spacing}`: Hatch Fill of the closed area around a
  sheet point, as the drawing's Hatch draws it, bounded by the view's
  edges, what is drawn on the sheet and the sketch's own curves (hidden
  ones too), holes included; recomputed whenever the sketch changes.

The `drawing_sketch` query answers its curves (`"id"`, the sheet
geometry, `"width"`, `"pattern"`, `"construction"`, `"reference"`,
`"hidden"`; projected curves are the `"reference"` ones), points, constraints, dimensions (`"value"`,
`"driven"`, `"measured"`), hatches, the view's `map`, whether it shows
the 2D drafting (`model_space`), the degrees of freedom left (`dof`) and
`warnings`. The view's row in `drawing` and the
Drawings panel rows list its sketches.

In a view with breaks the sketch keeps its true-size coordinates and
follows the breaks as the view's own lines do. The `map`'s `breaks` name
each band (`{"axis": 0 | 1, "from", "to", "gap"}`: x or y of the view's
coordinates in mm, the gap in paper mm; empty without breaks): a sheet
point is `place + scale * (closed(turned(p, turn)) - closed(anchor))`,
where `closed` moves what lies beyond a band back by its length less its
gap. A curve is cut at the bands: it also answers its `pieces` on the
sheet, each a `line`, an `arc` or a `polyline`, none when the whole curve
lies in a part the view leaves out; its `line` and `arc` stay the whole
curve's. A point there says `"in_break": true`; it is not drawn, has no
marks and no click picks it, and a click in the gap gives no point of a
sketch (refused in words), only a place for a dimension's text.

A parameter, a table or a column that a driving value reads is not
deleted: `delete_parameter`, `delete_table` and `set_table` without the
column are refused, naming the drawing (`parameter Reach is used by a
sketch dimension of the drawing Drawing1`; one of another component than
the root: `… Drawing1 in Bracket`). A feature's parameter that one reads
stays as a user parameter when the feature goes, and a sketch's radius
made a diameter leaves the value as it was. Tests:
`core/model-tests/drawing/src/drawing_sketch_users_6734_tests.rs` and
`drawing_parameter_users_6738_tests.rs`.

The sheet draws each shown sketch as a group `view-sketch` (id
`V<view>S<sketch>`), so the print, PDF, SVG, DXF and DWG exports carry
it; the DXF line types `DOT` and `DASHDOT` and the matching layers are
added for the Dotted and Dash Dot patterns.

Code: `core/model/src/drawing/view_sketch_def.rs`,
`core/model-api/src/drawing_sketches.rs`. Tests:
`core/model-tests/drawing/src/drawing_sketch_5811_tests.rs`. The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#drawing-sketches-under-a-view-mitcad5811).

### Editing overlays of a drawing sketch

The `drawing_sketch` query also answers what an open sketch's editing
overlays draw, in sheet millimetres. Everything is mapped
through the view's map and the sketch's turn point by point, so it lies
right at every view scale and turn:

- `marks`, in the same form as the `constraints` of `drafting_view`
  ([2D drafting](drafting.md)): `symbols` (each active constraint's
  `kind` as the sketch names it, beside each item it holds: a point,
  a line's or an arc's middle, a circle's rim at 45°; a coincidence at its
  point only; `state` `redundant` or `conflicting`), `dynamic` (each
  active dimension: `constraint` and `name` its id, `kind`, `expression`
  the driving value as written or what a driven one measures, `text` its
  label, `driven`, `text_at` where its value was placed, and `shape`:
  `linear {a, b, angle}` for lengths and distances, `angular {center,
  start, sweep, reach}` for angles, arc lengths and arc angles, `round
  {center, radius, diameter}` for radii and diameters; other kinds are
  not drawn), `fully_constrained` (the outlines of the sketch's own fully
  constrained curves, flat `x0, y0, x1, y1, …`), `fully`, `groups` and
  `unmet` (1 when the sketch does not solve, with no marks).
- `free`: the ids of the sketch's own curves (projected ones aside) that
  its constraints and dimensions do not yet hold in place.

A label shows the measured value (up to three decimals, an angle in
degrees with `°`); a driven one is in brackets, and a driving value
written with names also shows what it gives (`width / 2 = 20`).

```json
{"query": "drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 1}
→ {…, "marks": {"symbols": [{"constraint": "k1", "kind": "horizontal", "entity": "c3", "at": [150, 200]}],
               "dynamic": [{"constraint": "k2", "kind": "length", "name": "k2", "expression": "10 mm",
                            "text": "10", "driven": false,
                            "shape": {"type": "linear", "a": [140, 200], "b": [160, 200], "angle": 0}}],
               "fully": 0, "groups": 1, "unmet": 0, …},
      "free": ["c3", "c6"], …}
```

The edits the overlays send are the ones above: a dragged point is
`move {point, to}`, a value edited in place is `set_value {dimension,
value}`, and a picked mark deleted is `delete {items}`. `hide` on a
projected curve stays refused: the curve is the view's own edge, which
the view draws and its annotations depend on.

Code: `core/model-api/src/drawing_sketch_marks.rs`. Tests:
`core/model-tests/drawing/src/drawing_sketch_5832_tests.rs`. The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#drawing-sketches-editing-overlays-on-the-sheet-mitcad5832).

### The design sketch's commands on a drawing sketch

A drawing sketch keeps the design sketch's own entities, constraints and
dimensions, so the design sketch's `sketch.*` commands edit it too: a
command names it with `"drawing_sketch": {"drawing", "view", "sketch"}`
in place of `"sketch"`, and its points are the sketch's own coordinates
(true size, in mm; the `drawing_sketch` query's `map` puts them on the
sheet). Each command that changes the sketch is one undo step, named as
the design sketch names it with the view and the drawing after it (`Add
Line to Sketch1 in view 1 of Drawing1`). Nothing of the design changes:
the sketch's driving values stay as written in the sketch, and no
parameter is added to the design. Projected curves stay fixed reference
curves, linked to the view's edges.

```json
{"cmd": "sketch.add_line", "drawing_sketch": {"drawing": "Drawing1", "view": 1, "sketch": 1},
 "start": [5, 5], "end": [15, 6]}
{"cmd": "sketch.add_dimension", "drawing_sketch": {"drawing": "Drawing1", "view": 1, "sketch": 1},
 "dimension": {"type": "length", "line": "c3"}, "value": "10 mm"}
{"query": "drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 1, "form": "sketch"}
```

- The commands taken are those whose results a drawing sketch keeps
  (points, lines, circles and arcs with their constraints and
  dimensions): `add_point`, `add_line`, `rectangle`, `circle`, `arc`,
  `polygon`, `slot`, `add_constraint` (with `check` too), `add_dimension`,
  `set_dimension`, `set_driven`, `set_signed`, `set_diameter`,
  `set_dimension_text`, `set_active`, `remove`, `set_construction`,
  `set_fixed`, `drag`, `move`, `scale`, `offset`, `mirror`, `trim`,
  `extend`, `break`, `fillet`, `chamfer`, `extend_to_meet`,
  `separate_point`, `add_equal_spacing`, `edit_equal_spacing`,
  `auto_constrain` and the outline repairs `join_open_ends`,
  `close_with_line`, `remove_duplicates`, `merge_regions`,
  `fit_lines_and_arcs`, `check` and `clean_up`, each with the same fields
  as on a design sketch. Any other is refused in words, and so is an edit
  that would leave something else in the sketch. The JSON Schemas of these
  commands (`model_reference {"command": "sketch.add_line"}`) list
  `drawing_sketch` beside `sketch`: one of the two is given.
- A repair's `place`s are in the sketch's own coordinates, `[x, y, 0]`.
- An offset's curves are kept as plain curves, not linked to their
  source: `offset` takes `"constrained": false` and is refused without it.
- A value a command writes by another value of the same sketch (the later
  corners of one `chamfer` follow the first one's) is stored as what that
  value says, since a drawing sketch's values have no names.
- The answer is the design sketch's, with `drawing_sketch` in place of
  `sketch` and the degrees of freedom left (`dof`).
- The `drawing_sketch` query with `"form": "sketch"` answers the sketch
  in the `sketch` query's form (its entities with their solved geometry,
  constraints, dimensions with their expressions and what they measure,
  the solve's status and notices), with `drawing_sketch`, the view's
  `map`, the sketch's own `frame` (the XY plane) and the `projected`
  curves. A drawing sketch has no regions and no profiles.

Code: `core/model-api/src/drawing_sketch_editor.rs`, and
`core/model/src/document/sketch_redirect.rs` (the sketch edits of the
command go to the drawing sketch's definition in place of a sketch
feature). Tests:
`core/model-tests/drawing/src/drawing_sketch_5837_tests.rs`, through the
MCP server `tools/cli/mcp-drawing-sketch-test.py`.

## Leaders and offsets between a sheet's views

A sheet's **links** hold what two of its views show together: a design
view of the model and a model space view of the 2D drafting (Plot to
Sheet, Model Space View), two of either, or one of them and the sheet. A
**linked leader** points from a symbol of the drafting at a part of the
model (or the other way): a thin line from its second point to an
arrowhead on its first, with its text, if it has one, beside the second.
An **offset** places one view by another: its second point's view moves
along the sheet's x or y so that the second point lies the offset's
distance from the first, and stays so whenever the drawing changes
(after every command, within that command's undo step: the first
reference stays, the second view follows it). Two offsets of a view, one
along x and one along y, hold it in place. A dimension placed between
views measures them as before and moves nothing.

Each point is one of:

- a **design view's pick** (`{"view": 1, "pick": {…}}`, as the
  `drawing_pick` query answers it, a point along a centerline too), or a
  click on it (`{"view": 1, "at": [x, y]}`: the pick nearest it); found
  again through the view's projection whenever it is used, so it
  follows the model and the view;
- a **point of the drafting** a model space view shows: a drafted item
  of the model space by its handle and its point there
  (`{"view": 2, "entity": "2A", "point": [x, y]}`, the drawing's unit),
  or a click on the view (`{"view": 2, "at": [x, y]}`: the drafting's
  snap point nearest it, as `drafting_viewport_snap` finds it). Block
  references count with the entities of their blocks. The point is kept
  in the item's own frame (a block reference's block, a text's
  insertion point, another item's lower left corner), so that it
  follows the item when it is moved, and a block reference's when it is
  turned or scaled; it must lie inside what the view shows;
- a **point of the sheet** (`{"at": [x, y]}`, sheet millimetres).

An offset's **distance** is a length of its first point's space: the
drafting's unit at its model space view's scale (at 1:10 a plan's
1000 mm is 100 mm on paper), the model's millimetres at a design view's
scale, paper millimetres on the sheet; signed, from the first point to
the second along the axis. Changing the first view's scale changes the
paper distance; the second view follows. `drawing_link_distance` writes
and reads it in the units and format of that space.

A link whose view or item is gone, hidden, or outside what its view
shows, is kept and said to be lost (`drawing_links`, the `drawing`
query's sheet warnings): nothing moves and no other item is taken. An
offset that cannot hold (its view kept in line with its parent along
that axis, or offsets that contradict one another) is said so too.

### `add_drawing_link`

```json
{"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "leader",
 "first": {"view": 1, "at": [120, 140]},
 "second": {"view": 2, "entity": "2A", "point": [10, 5]}, "text": "V1"}
{"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
 "first": {"view": 2, "entity": "2A", "point": [0, 0]},
 "second": {"view": 1, "at": [120, 140]}, "axis": "x", "distance": 1000}
```

- `type`: `leader` or `offset`; `first` and `second` the two points as
  above, on views of `sheet`.
- A leader: `text` (optional), no `axis` or `distance`.
- An offset: `axis` (`x` or `y`) and `distance`; left out, the distance
  there is now (a view dropped in place and then held there). Its
  second point is on the view it moves, not on the first point's view.
- Refused in words: an offset of a view kept in line with its parent
  along that axis (a projected view beside or above it: hold it along
  the other axis or turn its alignment off), one held along that axis
  by another offset already, an offset whose first point would move
  with the view it moves (the view itself, a view from it, or one held
  to it), a point that is not found (nothing to hold on to near a
  click, an item gone, a point outside the view's window).
- One undo step, `Add Linked Leader` or `Add Offset`; the view moved by
  the offset with it. Answer: `drawing`, `sheet`, `link` (its id, the
  drawing's own, apart from its annotations' and views') and `entry` (as
  `drawing_links` lists it).

### `edit_drawing_link`

```json
{"cmd": "edit_drawing_link", "drawing": "D1", "link": 1, "distance": 1200}
{"cmd": "edit_drawing_link", "drawing": "D1", "link": 2, "text": ""}
```

`first`, `second` (picked again), a leader's `text` (an empty one takes
it away), an offset's `axis` and `distance`; at least one. The view
moves to hold the offset as edited. One undo step, `Edit Linked Leader`
or `Edit Offset`. Refused as `add_drawing_link` is, and for an axis or a
distance of a leader, a text of an offset.

### `delete_drawing_link`

```json
{"cmd": "delete_drawing_link", "drawing": "D1", "link": 1}
```

Removes it; the views stay where they are. One undo step, `Delete
Linked Leader` or `Delete Offset`. Answer: `drawing`, `sheet`,
`deleted`.

### `drawing_links` query

```json
{"query": "drawing_links", "drawing": "D1", "sheet": 0}
```

The sheet's leaders and offsets (`links`), each as it is kept (`id`,
`type`, `first`, `second`, `text`, `axis`, `distance`) with `ends` (its
two points on the sheet now, sheet millimetres, `null` for one lost),
an offset's `scale` (paper millimetres per unit of its distance),
`paper` (its distance on the paper) and `measured` (the distance there
is now, in its unit), `held` and, when it is false, `error` (why: lost,
or not holding).

### `drawing_link_distance` query

```json
{"query": "drawing_link_distance", "drawing": "D1", "link": 1, "text": "12'6\""}
{"query": "drawing_link_distance", "drawing": "D1", "sheet": 0,
 "first": {"view": 2, "entity": "2A", "point": [0, 0]},
 "second": {"view": 1, "at": [120, 140]}, "axis": "x"}
```

An offset's distance as the space it is measured in writes it, and one
typed as it is read there: of an offset of the drawing
(`link`: the distance it holds), or of one to be made (`first`, `second`
and `axis` as `add_drawing_link` takes them: the distance there is now).
Changes nothing. Answer:

- `distance`: in the offset's own measure, as the commands take it (the
  drafting's unit from a plan, the model's millimetres from a design view,
  paper millimetres from the sheet);
- `shown`: written so that it can be typed again: from a plan in the
  drawing's drafting unit and length format (`12'-6"`), from a design view
  in the design's length unit and Length Display, from the sheet as
  decimals of the drawing's Paper Units, else the sheet's Units, else the
  design's;
- `unit`: the unit a plain number is typed in there (`inches`,
  `millimeters`, …);
- `typed`, with `text`: the distance typed, in the same measure as
  `distance`; `null` for a text that is no length. Read as the drafting
  commands read a length: a number or a fraction in that unit, or feet and
  inches in any (`12'6"`, `1'-6 1/2"`, `6"`), signed.

Refused for a leader, which has no distance, and where a point is not
found.

### `drafting_viewport_snap` query

```json
{"query": "drafting_viewport_snap", "drawing": "D1", "view": 2, "at": [150, 120]}
```

The point of the drafting a click on a model space view takes, as a
link's point does: the nearest end, middle, centre, quadrant, node,
crossing or insertion point of the drafting it shows (the entities of
block references too, not those on a layer the view freezes) within `aperture` paper millimetres (2 when left
out). Answer: `entity` (the drafted item's handle; a block reference's
own for a point of its block; `null` where nothing is near), `point`
(the model space point, the drawing's unit), `at` (where it is on the
sheet) and `snap` (its object snap). Refused for a view that shows no
drafting.

A model space view is placed by one of its points too: `anchor`
(`{"model": [x, y], "at": [x, y]}`) of `drafting_add_viewport` and
`drafting_edit_viewport` puts that point of the model space on that
sheet point, instead of the view's middle on `place` ([the model space
on a sheet](drafting.md#2d-drafting-the-model-space-on-a-sheet)). It
places once: the view can be moved freely afterwards, unless an offset
holds it.

Code: `core/model-api/src/view_links.rs` (`end_of`, `hold_sheet`,
`lay_out_links`, `LinksBefore`, `DistanceForm`), `core/model/src/drawing/view_link_def.rs`
(`ViewLink`, `LinkEnd`, `item_frame`, `hold_offsets`),
`core/model-api/src/drafting_viewports.rs` (`ViewportAnchor`). Tests:
`core/model/src/drawing/view_link_5816_tests.rs`,
`core/model-tests/drawing/src/view_links_5816_tests.rs`. The
application:
[app/COMMANDS.md](../../../../app/COMMANDS.md#drawings-linked-leaders-offsets-and-plots-placed-by-a-point-mitcad5816).

### Circles seen tilted

A circle or an arc whose plane is neither square to the line of sight nor
along it (any circle of an isometric view that is not square to it, a
hole in an inclined face) is drawn as an ellipse, or an arc's part of one,
and seen as that ellipse (`Seen::Ellipse`, `SeenEllipse`; a plane within
1e-4 of the line of sight, as a sine, is edge on, `annotate::EDGE_ON`):

- **Picked** on the ellipse, all the way round, within the reach of an
  edge ([What a click picks](#what-a-click-picks)); an arc only where it is
  drawn. A click inside the ellipse, on its long axis too, is not on it.
- **Marked** by the ellipse: `drawing_pick` answers `"seen": "circle"` and
  one item, `{"polyline": [[x, y], …], "closed", "pen"}`: points of the
  outline whose chords lie within 0.01 mm of paper of it, `closed` true for
  a whole circle (its first point is not repeated) and false for an arc,
  from one end to the other. Its centre is not among the `items`.
- **Leaders** (a note's or a balloon's arrow, a datum label's triangle)
  stand on the outline, at its point nearest the click, and slide along it.
- **Radii and diameters** keep the circle's true size and lie along the
  ellipse's long axis, where the diameter is seen at full length
  (`SeenEllipse::long_axis`). A tangent or an extreme point of it is an end
  of that axis.
- **Edit Line** finds the ellipse's lines as the edge's.
- It counts by its centre in a centerline, makes no angle, and takes no
  crossing with another edge.

Code: `core/model-drawing/src/seen_ellipse.rs`, `annotate::seen_curve`;
the application's marks: `DrawingSheetView::paintAnnotations`. Tests:
`core/model-drawing/src/seen_ellipse_6148_tests.rs`,
`core/model-tests/drawing-views/src/tilted_circle_pick_6148_tests.rs`,
`cli.drawing_tilted_circle_pick`, `app/tests/drawing_sheet_view.cpp`.

## The revision table's place

A template's `revision_table` has a `place`:

- `above_block`, the default, left out of the file: on the title block's
  top edge, its header at the bottom, the latest revision on top.
- `frame_top_right`: in the frame's upper right corner, its right edge on
  the frame's right edge and its top on the frame's top, its header on
  top and the revisions below it in order, the latest at the bottom.

Its `rows`, `columns` and width are the same in either place: while the
description has no width the table is as wide as the title block (or as
its columns, when they need more), with one as wide as its columns.
`show_title_block: false` leaves the table out in either place.

```json
{"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": {"width": 406.4, "height": 266.7},
 "revision_table": {"rows": 4, "place": "frame_top_right"}}
```

**What fits** (`SheetTemplate::fits`). The block fits in the frame without
the table's room. The table's whole box (all its rows and its header, 5 mm
each) fits in the frame and overlaps nothing the title block draws: its
outline, its lines, its fields' cells, its images and the projection
symbol (more than 0.05 mm into it). What is drawn counts, not the block's
whole box, so that a block as high as the frame with its cells along the
bottom takes a table in the corner, while a block whose top edge or a cell
would run through the table is refused.

**The free area.** Views placed without `at`, a new view's scale and the
hole table of an export keep clear of the table's whole box from the start
(`SheetTemplate::free_band`): they go in the band across the frame between
the title block and the table's bottom; with a block that reaches up beside
or behind the table, in the highest band its lines and cells leave under
it. A drawing table docked to the frame's top there, its upper right
corner for example, sits flush under the revision table
([Docked
tables](#docked-tables)).

**Refusals.** Their lengths are rounded to 0.1 mm, and a sentence says
what would fit: the highest title block with the table as it is and, when
at least one row fits, the most rows with the block as it is. For example
*template company: its title block and revision table (406.4 × 291.7 mm) do
not fit in its frame (406.4 × 266.7 mm) on a 431.8 × 279.4 mm sheet. Make
the title block at most 241.7 mm high.*, or *template company: its revision
table (406.4 × 25 mm) in the frame's upper right corner overlaps its title
block (406.4 × 250 mm). Make the title block at most 241.7 mm high, or show
at most 2 revision rows.* A block wider than the frame gets no such
sentence, as neither helps it. Each size is written with × and nonbreaking
spaces (U+00A0), which keep it and its unit on one line.

Import Template… finds a table above the block only.

Code: `RevisionPlace`, `SheetTemplate::corner_table`, `free_band`, `fits`
(`core/model/src/drawing/template_def.rs`), `revision_table`
(`core/model-drawing/src/template.rs`), `Outlines::revisions`
(`core/model-drawing/src/table_dock.rs`), `view_area`
(`core/model-api/src/drawings.rs`). Tests:
`core/model-tests/drawing/src/revision_place_6259_tests.rs`. The
application: [app/COMMANDS.md](../../../../app/COMMANDS.md#the-revision-tables-place-in-edit-title-block-mitcad6259).

## Drawing sketches on a model space view

A model space view shows the 2D drafting instead of the model
([2D drafting](drafting.md)), so a drawing sketch on it
([Drawing sketches](#drawing-sketches)) projects drafted lines instead of
edges. Everything else of the sketch is the same: its commands, its true
size and what its own curves draw.

```json
{"cmd": "add_drawing_sketch", "drawing": "Drawing1", "view": 1, "project": true}
{"cmd": "edit_drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 1, "edits": [{"op": "project", "at": [180, 130]}]}
{"cmd": "edit_drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 1, "edits": [{"op": "project", "drafted": {"entity": "2F", "references": [{"reference": "3A"}]}}]}
```

- **What is projected**: lines, arcs, circles and each segment of a
  polyline, those a block reference shows too (nested ones, each copy of an
  arrayed one, what a clipped one leaves). Texts, hatches, dimensions,
  ellipses, splines and construction lines are not, nor a circle or an arc
  that a reference scaled unequally shows as an ellipse. What the view does
  not show is left out: outside its window, on a layer that is off or
  frozen, or frozen in the view. A line the window cuts is projected whole.
- **`project: true`** of `add_drawing_sketch` takes all of them, at most
  400; with more, none is projected and `warnings` say so.
- **`project`** takes the one nearest a click within 3 mm on the paper, or
  the one `drafted` names. A `pick` is refused there, and `drafted` on a
  view of the model.
- **`drafted`** names a drafted item: `entity` its handle, `segment` a
  polyline's segment (from 0), and `references` the block references it is
  seen through, the model space's own first: each its handle, with `column`
  and `row` (from 0) for a copy of an arrayed one. The design file keeps a
  projected curve's link so (`{"curve": "c3", "drafted": {…}}`), and one to
  an edge as before (`{"curve": "c3", "pick": {…}}`).
- **True size**: the sketch is in millimetres of the drafting, whatever the
  view's scale: a dimension on a drafted line of 2 inches reads 50.8 mm at
  1:10 too.
- **Following**: the projected curves are fixed reference curves, moved
  each time the sketch is edited or drawn to where the view shows the
  drafted items: after an edit of the item, a move, turn or scale of a
  reference, and a change of the view's window, scale or turn. When the window
  moves over the drafting, a sketch with such curves moves with the
  drafting, its own curves too, in the window's undo step.
- **Lost**: an item deleted, on a layer no longer shown or outside the
  window leaves its curve where it was, and `warnings` say so; shown again,
  the curve follows it again. A view pasted into another drawing keeps the
  curves without their links, since that drawing has a drafting of its own.
- **`pen`** on such a curve is refused: the drafting draws the line, with
  its own line type and weight.
- A drawing sketch never changes the drafting.

### `drafting_viewport_curve` query

The drafted line, arc, circle or polyline segment a click on a model space
view picks, as `project` takes it, for a pointer over the sheet:

```json
{"query": "drafting_viewport_curve", "drawing": "D1", "view": 1, "at": [175, 170]}
```

Its answer for a line of a block reference:

```json
{"drawing": "D1", "sheet": 0, "view": 1,
 "drafted": {"entity": "2F", "references": [{"reference": "3A"}]},
 "seen": "line", "items": [{"line": [[160, 170], [190, 170]]}]}
```

- `at`: the click, sheet millimetres; `reach`: how far from it a curve is
  taken, paper millimetres (3 when left out).
- `drafted`: what names it, null with nothing there (then no `seen` and no
  `items`). `seen`: `line`, `arc` or `circle`. `items`: the curve on the
  sheet, as `drawing_pick` marks an edge.
- Refused for a view that shows no 2D drafting.

Code: `core/drafting/src/drafted_curves.rs` (what counts, and finding an
item again), `core/model/src/drawing/view_drafting_def.rs` (in the view's
coordinates), `core/model-api/src/drawing_sketches.rs`,
`core/model-api/src/drafting_viewport_curve.rs`. Tests:
`core/model-tests/drawing/src/drawing_sketch_6831_tests.rs` and
`core/drafting/src/drafted_curves/tests.rs`. The application:
[its command note](../../../../app/command-notes/drawing-sketch-model-space.md).

## A leader's point on edited geometry

The arrow of a leader (a note, a hole callout, a datum label, a feature
control frame, a material or process note) stays on its pick when the
model changes. Only `at`, the point as picked, is kept, and
the arrow is worked out from it on the pick as it is now:

- **a circular edge**: the point of the edge's circle, in its own plane
  and of its radius, in the direction `at` lies in from its axis. A rim
  that moved along its axis or became larger takes the arrow with it, on
  the side picked;
- **a round face**: the same direction, as high along the axis as `at`;
- **a planar face, a straight edge, an axis**: `at` brought onto it;
- **an arc, and a face within its boundary**: where the edge or the face
  ends short of that point, its nearest point (the kernel's
  `nearest_point`); a planar face picked without `at` keeps its middle;
- **a mesh's face or body**: `at` itself while it lies on the triangles,
  else the nearest point of the triangles as they are now.

The direction is read from `at` in the pick's own coordinates, so that it
turns with the pick's occurrence. A pick that is gone breaks the
annotation, as before: its arrow never moves to another element.

Code: `note_shape`, `on_its_pick` (`core/model-api/src/annotations.rs`),
`nearest_on_pick` (`core/model-api/src/analysis.rs`). Tests:
`core/model-tests/analysis/src/leaders_on_rims_6677_tests.rs`; on a mesh,
with the OCCT kernel, `cli.annotation_mesh_leaders`
(`tools/cli/tests/annotation_mesh_leaders.json`).

## A length's line dragged

`drawing.line_reach` of a length with a planar pick says how its lines go
on when `line_offset` changes, so that a drag shows what the edit then
makes. It is in mm along the plane's `y` from the zero in
use, the place `line_offset` is measured from:

| Field | Meaning |
|---|---|
| `sides` | `[against, along]`: the zero of a line on the side against `y` (a negative `line_offset`) and of one along it; the one in use is 0. Between two planes these are their edges on each side. |
| `outlines` | per pick `[low, high]`, how far its face's outline reaches against `y` and along it; `null` where the extension line leaves the zero (an edge, a vertex). |

A length without a planar pick has no `line_reach`: both zeros are at its
ends. The line dragged across alone is one `edit_annotation` with the
`line_offset` from the zero of the side it is released on; released between
the two zeros it goes to the nearer one. Moving a length's text with its
line is one `edit_annotation` with `line_offset` and `text_offset`; each
can still be set alone:

```json
{"cmd": "edit_annotation", "name": "Offset1", "line_offset": 18, "text_offset": [4, 0]}
```

Code: `LineReach` (`core/model-api/src/annotations.rs`), `movedLength`,
`movedLengthLine` (`app/view/MeasurementDrawing.cpp`). Tests:
`an_offset_of_planes_leaves_the_body_at_its_outline`
(`core/model-api/src/annotations.rs`),
`a_dimension_is_drawn_in_its_plane_relative_to_its_picks`
(`core/model-tests/analysis/src/annotation_tests.rs`).

## Inspection balloons and tables

An inspection report on the drawing: inspection balloons
number its dimensions and annotations, an inspection table lists them with
cells to fill in by hand, and fiducials show an item's number elsewhere on a
sheet. They are annotations of their sheet, not of a view, with ids from the
drawing's annotations' ids.

| Command | Fields | Result |
|---|---|---|
| `add_inspection_balloons` | `drawing`, `annotations` (ids, on any of the drawing's sheets) | `drawing`, `balloons` (each `annotation`, `item`, `of`, `sheet`): a balloon beside each annotation on its own sheet, numbered on in the order given. One that has a balloon keeps it; refused when all of them have. One undo step |
| `renumber_inspection_balloons` | `drawing` | `drawing`, `renumbered` (how many numbers changed), `removed` (the balloons and fiducials taken away): the balloons whose annotation was deleted go with their fiducials, the others are numbered from 1 without gaps in their order. One undo step; none when nothing changes |
| `add_fiducial` | `drawing`, `sheet` (0), `item` (an inspection item's number), `at`, `view` (optional: the view it moves with) | `drawing`, `annotation` |
| `add_inspection_table` | `drawing`, `sheet` (0), `at` (its upper left corner), `table` (settings, as [every table's](#tables-on-drawing-views)), `own_columns`, `sign_off` (true) | `drawing`, `annotation`; it starts with the format its sheet's template keeps for inspection tables |

```json
{"cmd": "add_inspection_balloons", "drawing": "D1", "annotations": [1, 2, 3, 4]}
{"cmd": "add_inspection_table", "drawing": "D1", "sheet": 1, "at": [30, 280], "own_columns": ["Gauge"]}
{"cmd": "add_fiducial", "drawing": "D1", "sheet": 0, "item": 2, "at": [85, 220], "view": 1}
{"cmd": "renumber_inspection_balloons", "drawing": "D1"}
```

**What is numbered.** A dimension or any other annotation of a view or of
what is drawn on the sheet, a text, a table; not a line, an arc, a hatch or
another inspection item, and none that is hidden or broken. An annotation
has one balloon at most.

**A balloon** is a number in a hexagon on a short leader from its
annotation, placed clear of the sheet's texts and other balloons, and keeps
its place relative to the annotation. It is hidden with its annotation. When
the annotation is deleted or broken, the balloon is `broken` and its row's
dimension shows `?`. Deleting a balloon takes its fiducials along; deleting
a view or a sheet takes the balloons and the fiducials on it.

**A fiducial** is the number in a triangle, with no datum behind it.
`add_fiducial` with a `view` keeps its place from the view's.

**`edit_drawing_annotation`** moves them (`at`, `move`), sets `height`,
`color` and `text_color`, a table's `table`, and takes `inspection`:

| Field of `inspection` | Of | Meaning |
|---|---|---|
| `cells` | a balloon | what is typed for its item in the tables, by the columns' keys: `{"name": "Width", "own:Gauge": "Caliper"}`; `null` or a blank text clears one |
| `own_columns` | a table | the names of its own columns, all of them in their order |
| `sign_off` | a table | the final sign-off row, on or off |

**The table** has a row for each inspection balloon of the drawing, whatever
sheet it is on, by default in the order of the numbers. Its columns:

| Column | Header | Cell |
|---|---|---|
| `item` | Item Number | the number |
| `name` | Name | typed |
| `dimension` | Dimension | a dimension's value as its sheet writes it, without its tolerance; a hole callout's lines. Of another annotation: typed, else a note's or a text's words |
| `tolerance` | Tolerance | the dimension's tolerance as its sheet writes it (`±0.05`, `H7`), a feature control frame's; else typed |
| `fiducial` | Fiducial | the sheet and zone of each of the item's fiducials (`Sheet1 B2`) |
| `inspected_value`, `inspection_date`, `inspector` | Inspected Value, Inspection Date, Inspector | blank, for the inspector |
| `own:<name>` | the name | typed; a column named in `own_columns` |

The typed cells are the balloon's, so that they stay with their item however
the table is sorted, and every table of the drawing shows them; a cell the
annotation writes itself takes no text. The sign-off row under the rows has
cells labelled Serial Number, Purchase Order, Company Name, Signatory,
Date-Time and Signature.

**The zone** in the Fiducial column is the field that the frame of the
fiducial's sheet marks there, by the rule of [A sheet's
zones](drawing-views.md#a-sheets-zones): ISO 5457 on the A sizes and a size
of its own (letters from the top down, numbers from the left), ASME Y14.1 on
the ANSI sizes (letters from the bottom up, numbers from the right). On a
sheet without `zones` the same fields are counted over the whole sheet,
whatever its margins. The column follows `zones`, the sheet's size and
orientation, and the fiducial, each time the table is drawn.

**The `drawing` query** lists them among the drawn sheet's annotations with
`view` null: `inspection_balloon` (`item`, `of`, `offset`, `cells`),
`fiducial` (`item`, `balloon`, `at`, `on_view`) and `inspection_table`
(`columns`, `available`, `own_columns`, `sign_off`, `cells`, `items`: each
row's `item`, `balloon`, `sheet`, `broken` and `box`; `typed_cells`: the
cells that take a text, each `balloon`, `item`, `column`, `text` and `box`).
The drawing's `inspection` lists its items over all sheets: `item`,
`balloon`, `sheet`, `of`, `name`, and `lost` when the annotation is gone.

**Its format in the sheet template.** `save_drawing_table_format` and
`apply_drawing_table_format`
([Table formats](#table-formats-kept-in-the-sheet-template)) take an
inspection table; the template keeps the format as `inspection_table`, with
its `own_columns` and `sign_off`.

**The PDF's fields.** `export_drawing` writes the blank cells to fill in by
hand (the inspector's three columns, own columns' cells with nothing typed,
the sign-off row) as text fields of the PDF's form over their cells, and the
Signature cell as an unsigned signature field. `"fillable_fields": false`
(true when left out) writes a plain PDF. The other formats and the print draw
the cells empty; a drawing without an inspection table has no form.

Code: `core/model/src/drawing/inspection_def.rs`,
`core/model-drawing/src/inspection.rs`, `pdf_form.rs`,
`core/model-api/src/drawing_annotations/inspection.rs`. Tests:
`core/model-drawing/src/inspection_6963_tests.rs`,
`core/model-tests/drawing/src/inspection_6963_tests.rs`,
`core/model-tests/drawing/src/fiducial_zones_7074_tests.rs`,
`tools/ui-drawing-inspection-test.sh`. The application:
[inspection-balloons.md](../../../../app/command-notes/inspection-balloons.md).

## Picks on the legs of an angled section

An angled section draws each leg of its line turned into the first one's
plane, so an edge that runs across a bend is drawn once on
each. A pick on such a view has `leg`, the leg it was picked on: 1 for the
leg after the first bend, 2 for the next; left out for the first leg, and on
every other view.

```json
{"body": "F4.b0", "edge": "E{F4:side(c2)|F4:end(c2)}", "leg": 1}
```

`drawing_pick` gives it, and an annotation keeps it. A pick given without it
is the first leg's that shows what it names; where the leg of a kept pick no
longer shows it (the section's line was moved), the first leg that does
stands in. An offset section draws the model once, unturned: its picks have
no `leg`.

Code: `ViewPick::leg` (`core/model/src/drawing/annotate_def.rs`),
`ViewAt::placings_for`, `with_leg`
(`core/model-api/src/drawing_annotations/legs.rs`). Tests:
`an_edge_across_a_bend_is_picked_on_the_leg_it_was_clicked_on`
(`core/model-tests/drawing-views/src/section_legs_6999_tests.rs`).

## Centered dimension text on the grid

`edit_drawing` takes `center_dimension_text` (a boolean, false when a
drawing has none; the `drawing` query answers it): the drawing's Center
Dimension Text. It acts only while `snap_grid` is on too, on `linear`
dimensions, whatever their direction, on a view (its view's grid) or of
what is drawn on the sheet (the sheet's grid):

- the text stays in the middle between the extension lines (no
  `text_offset`);
- the middle of the dimension line goes to where the way it moves out
  along (square to the dimension, through the middle of its picks) crosses
  the grid's line nearest the click or the drop: a horizontal dimension's
  line lies on a grid row, a vertical one's on a column, a slanted one's
  middle on a row when it runs nearer horizontal, else on a column.
  Dimensions over the same middle, one outside the other, are then evenly
  spaced. Along its line the middle is the picks' own, so that it is a grid
  point only where that way passes through one.

What follows it, with the `on_grid` of
[`add_drawing_annotation`](#add_drawing_annotation) and
[`edit_drawing_annotation`](#edit_drawing_annotation):

| With `on_grid` | Fields | Result |
|---|---|---|
| `add_drawing_annotation` | `at`, `on_grid` | placed so, in place of the text's slide along the line; every text of a `series` in the middle, the first line on the grid, the others from it as always |
| `edit_drawing_annotation` | `move` (or `at`), `on_grid` | dragged (placed) so |
| `edit_drawing_annotation` | `picks`, `on_grid` | re-attached: from where its line is with the new picks |

A click or a drag that takes the text clearly beyond an extension line
(further from the middle than half the way between the picks) leaves it
there, on the grid point nearest, as with the setting off. An edit's
`on_grid` changes nothing with either setting off, or on any other type. A
dimension stays as it is until it is moved, re-attached or centered. An
ASME value drawn past the line's end for want of room has no `text_offset`
and stays drawn there.

`drawing_snap` of a placing click answers `at` as the line's middle and
`text_at` the same place; of a drag, the `move` that takes the line and the
text there, `line_offset`, `text_offset` (null) and the `preview`. The
application then runs the command with `on_grid`. With `together` (several
items dragged by one snap) the drag snaps as with the setting off, and each
linear dimension's own `on_grid` puts it on the grid.

**Center Text.** `edit_drawing_annotation` with `"center_text": true` puts
a linear dimension's text back in the middle, and its line's middle on the
grid while Snap to Grid and Center Dimension Text are both on; one undo
step. Refused on any other type: `only a linear dimension's text goes back
to the middle between its extension lines`.

```json
{"cmd": "edit_drawing", "drawing": "D1", "snap_grid": true, "center_dimension_text": true}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3, "center_text": true}
```

Files: the drawing's `center_dimension_text`, left out when false.

Code: `DrawingDefaults::centering_grid`
(`core/model/src/drawing/def.rs`), `center_text`, `place_centered` and
`move_centered` (`core/model-drawing/src/grid.rs`),
`core/model-api/src/drawing_spacing.rs`,
`core/model-api/src/drawing_annotations/sheet_drawn.rs`. Tests:
`center_dimension_text_puts_a_lines_middle_on_the_grid_at_any_angle`
(`grid.rs`),
`center_dimension_text_keeps_a_linear_dimensions_text_in_the_middle`
(`core/model-tests/drawing-views/src/grid_snap_tests.rs`),
`a_dimension_of_what_is_drawn_snaps_as_it_is_dragged`
(`core/model-tests/drawing/src/sheet_drawn_5682_tests.rs`),
`tools/ui-drawing-center-text-test.sh`. The application:
[center-dimension-text.md](../../../../app/command-notes/center-dimension-text.md).

## An outline around a dimension's value

`inspection_outline` marks a dimension to inspect: one rounded capsule
around its value, its tolerance and its own texts, turned as they read. It
is independent of the
[inspection balloons](#inspection-balloons-and-tables):
it numbers nothing and adds no row to their table.

- Taken by a linear, an angle, a radius, a diameter and an ordinate
  dimension, of a view or of what is drawn on the sheet; anything else
  refuses it (`only a dimension has an inspection outline around its
  value`). `add_drawing_annotation` takes it, `edit_drawing_annotation`
  sets it with `true` and removes it with `false`, one undo step. A
  dimension re-attached as another type keeps it.
- The capsule reaches 0.35 letter heights above and below the texts; of
  several lines, and of a stacked tolerance, above the highest and below
  the lowest. It is drawn with the narrow line in the dimension's color, as
  two lines and two arcs of its group, so that the sheet and the PDF, SVG,
  DXF and DWG files have the same one, and it counts in its `box`.
- The layout makes room for it as for the text: the text gap (1 mm) between
  it and the dimension line, the arc or the shoulder, and around it in an
  ASME line's or arc's break. Where it would come nearer than that to an
  arrow, an extension line or a leader, the value goes to the nearest clear
  place: along the line, or away from it on the side its picks are not on
  (ISO), along the line or farther out on its elbow (ASME), outward or
  along the arc (an angle), up or out on a longer shoulder (a radius or a
  diameter seen end on). A radius seen from the side has its value slide
  only towards its rim, never past the axis to the other half.
  `text_offset` keeps what it was given; a drag (`move`) starts from where
  the value is drawn.

```json
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3,
 "inspection_outline": true}
```

Files: the annotation's `inspection_outline`, left out when false (designs
saved before have none and are drawn as before).

Code: `ViewAnnotation::inspection_outline`, `outlined`
(`core/model/src/drawing/annotate_def.rs`), `ValueText::outline`
(`core/model-drawing/src/annotate.rs`), the capsule and its clear place
(`core/model-drawing/src/annotate_outline.rs`: `capsule`, `clear_of`,
`LineEnds`). Tests: `core/model-drawing/src/annotate_outline_tests.rs` (the
five types under ISO and ASME with plain, stacked, limit, fit and
several-line values, long, short, moved; a drag's start; a side-on
radius's half through a drag; the files),
`a_stacked_tolerance_stands_upper_over_lower_with_a_gap_under_both_standards`
(`annotate_stack_tests.rs`),
`core/model-tests/drawing/src/inspection_outline_7749_tests.rs` (the
commands on what is drawn on the sheet, undo, redo, the file, the refusal).
The application:
[inspection-outline.md](../../../../app/command-notes/inspection-outline.md).

## Near and far sides of two rounds

A linear dimension measures between two circles, arcs or round faces to the
near or the far side of each, chosen apart: from the top of one arc to the
top of another, a wall between concentric circles, the overall height of
two holes. A pick of a round picked whole keeps its side in `tangent`:

```json
{"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
 "picks": [{"body": "F2.b0", "edge": "E{F2:side(c5)|F2:end}",
            "tangent": {"side": "near", "toward": [0, 1, 0]}},
           {"body": "F2.b0", "edge": "E{F2:side(c6)|F2:end}",
            "tangent": {"side": "far", "toward": [0, 1, 0]}}],
 "along": "vertical", "at": [260, 160]}
```

- `side` is `near` or `far`, `toward` the way from the centre to where the
  round was clicked, in the body's coordinates.
- **The contact points are not stored.** They follow from both rounds and
  the dimension's direction together, in the preview (`drawing_snap`'s
  `ends`), the placed dimension, after an edit of `along` or `reference`,
  after `picks` re-attached and when the part or the view changes. The
  value is their distance along the direction, and the extension lines
  start at them.
- **Near and far** along the direction: near is the side toward the other
  pick's centre or point, far the side away from it. Where neither lies
  before the other (concentric circles; two holes in a row measured across
  the row), near is the side clicked and far the one opposite: concentric
  circles of radius 10 and 6 clicked on one side give 4 with near and
  near, 16 with near and far. An arc that does not reach its point gives
  its end nearest it.
- **The other pick** may be a round's side, its centre, an extreme point of
  it (`extreme`: that point, whatever the direction) or the round whole
  (its centre). Against a straight edge, a corner or another point the side
  is stored as the tangent point it always was (`extreme`, [Tangent Near
  and Tangent Far](drawing-views.md#tangent-near-and-tangent-far)).
- **The direction** is `horizontal`, `vertical`, `aligned` (along the line
  between the centres), `parallel_to_edge` or `perpendicular_to_edge`. Left
  out, from the placing click as for two points; between concentric rounds
  vertical when placed beside them and horizontal above or below. `aligned`
  between concentric rounds is refused: `the centers lie on one point:
  choose Horizontal, Vertical or an edge for the direction`. An aligned
  dimension re-attached to concentric rounds takes the direction the first
  was clicked in.
- **`drawing_pick`** with `tangent` `near` or `far` answers such a pick when
  neither `from_edge` nor `from` is given, or when `other` (the pick made
  already, or for `pick` the one after it) is a round: `seen` the round,
  `tangent` the side, `at` the point clicked, `items` the round without its
  centre.
- Refused in words: a side of what is not round or not picked whole, a side
  in another annotation or series than a linear dimension between two
  picks, and a side alone.

Files: a pick's `tangent`, left out where there is none. Designs saved
before are read and drawn as they were.

Code: `ViewPick::tangent`, `TangentPick`
(`core/model/src/drawing/annotate_def.rs`),
`core/model-api/src/drawing_annotations/tangent_sides.rs` (`kept`,
`settled`, `auto_along`, `bound`). Tests:
`core/model-tests/drawing-views/src/tangent_sides_7829_tests.rs`,
`tangent_tests.rs` beside it. The application:
[drawing-tangent-sides.md](../../../../app/command-notes/drawing-tangent-sides.md).

## Parameter tables on drawings

A table of the design's parameters on a sheet: an annotation of `type`
`parameter_table`, on no view. Its rows are worked out from the parameters
whenever the sheet is drawn, so it follows Edit Parameters. It is kept,
saved, undone, moved, copied, pasted and duplicated with its sheet, and the
sheet, print, PDF, SVG, DXF and DWG draw it as every table.

```json
{"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "parameter_table",
 "at": [20, 250], "parameter_table": {"rows": "chosen", "parameters": ["length", "material"]},
 "table": {"columns": ["name", "value"], "title": "DATA"}}
{"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
 "parameter_table": {"rows": "all"}}
```

- `at`: its upper left corner on the sheet, mm; needed.
- `parameter_table`: which parameters it lists; what is given changes.
  - `rows`: `user` (default: the user parameters, a linked design's among
    them, as Edit Parameters lists them), `published` (those published in
    Edit Parameters; `favorites` is read as its other name), `all` (the
    model's own, `d1`, …, too) or `chosen`.
  - `parameters`: the chosen parameters' names, all of them. A name the
    design does not have is refused. Given to `add_drawing_annotation`
    without `rows`, they are the rows. Kept while `rows` is another one.
- `table`: the settings every table has ([Tables on drawing
  views](#tables-on-drawing-views), [A table's columns and
  rows](#a-tables-columns-and-rows)). `columns`: `name`, `value`,
  `expression`, `unit`, `comment`, any of them in any order; `name`,
  `value`, `comment` when left out. `sort`: any of the five, shown or not;
  `name` when left out. `title`: `PARAMETERS` when left out or `null`, `""`
  for none. Tags, origin, levels and grouping are refused.
- `height`, `color` and `text_color` as another table's.

A value is written as a text's `{param:Name}` writes it: with its unit, an
angle in °, a text parameter's words, the drawing's Decimal Separator. The
expression is as typed. Names, units and comments sort by their words and
the numbers in them (`d2` before `d10`), whatever their case; values by
their size, lengths before angles, other measures, plain numbers and texts.
An empty cell is last either way.

**Chosen parameters** are followed by name: a rename renames them in the
table too, and a deleted one drops out of it (Undo brings it back). In a
table pasted into another design, or a component's drawing copied with it,
the names are that design's or the copy's, as in a text.

The `drawing` query lists it with `view` null, `parameter_table` (`rows`,
`parameters`), `table`, `columns`, `available` (each `column`, `header`,
`default_header`), `sort`, `rows` (how many), `cells` (a row each),
`shown_title`, `default_title`, `grid`, `table_box` and `box`; its `label`
is its rows, `no parameters` for none. A sheet template's `table_formats`
keeps its look as `parameter_table` ([Table formats kept in the sheet
template](#table-formats-kept-in-the-sheet-template)); which parameters are
listed stays each table's own.

Files: a sheet's `parameter_tables`, left out where there is none; designs
saved before are read and drawn as they were.

Code: `core/model/src/drawing/parameter_table_def.rs`,
`core/model-api/src/drawing_annotations/parameter_table.rs`,
`PARAMETER_COLUMNS` in `core/model-leaves/src/drawing/tables_def.rs`. Tests:
`core/model-tests/drawing/src/parameter_table_8220_tests.rs`. The
application:
[parameter-table.md](../../../../app/command-notes/parameter-table.md).
