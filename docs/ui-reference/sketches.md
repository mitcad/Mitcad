# Sketches and palettes

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### Sketches

| Term | What it is | In the code |
|---|---|---|
| **Inactive** (constraint, dimension) | A sketch constraint or dimension kept in the sketch and drawn (pink), but left out of the solve until it is activated; an inactive dimension keeps its value. An import makes those its file does not meet inactive. Not *suppressed*, which is said of features and pattern copies, and not *driven*, which is a dimension that only measures. UI: *Activate*, *Deactivate*; the tooltip *Not applied: …*. | `Constraint::active`, `Dimension::active` (`core/sketch/src/lib.rs`), `sketch.set_active` |
| **Driven dimension** | A sketch dimension that measures and does not drive; a dimension that would over-constrain the sketch is added as one. Not a *reference dimension*. | `Dimension` without a value (`driven` in the JSON) |
| **Solve states** | **Fully constrained** (no degrees of freedom left), **N degrees of freedom**, **redundant constraints** (more than needed, consistent), **conflicting constraints** (they cannot all hold). Not *fully defined*, and not *over-constrained*, which does not say which of the last two is meant. | the solve status (`dof`, `fully_constrained`, `redundant`, `conflicts`; `core/model-api/src/sketch.rs`), `SketchPalette` |

In a 2D sketch, constraint symbols keep a fixed size as the view zooms.
Their rows stay close to the points or curves they belong to and leave
space for each symbol and dimension label to be selected individually,
also for the labels *Dimensions* hides, so that a label the hover
reveals never covers a symbol and the symbols do not move.
A symbol never covers a curve or a point the user can pick (a circle's,
an arc's or an ellipse's center, a point on no curve, and with
*Points* on every point): it keeps a few pixels clear of them, so
that a click or a drag there reaches the curve or point and not the
symbol (mitcad#4564).
When crowding moves a row farther away, a dotted leader connects it to
its point or curve and passes under the other labels and symbols.
The one exception to a row of individually visible symbols is a crowded
row (mitcad#4575): when a row of several symbols finds no place near its
point or curve but its first symbol alone does, that symbol is drawn
there in a square frame in the symbol box's own pen and size, standing
for the row. Resting the pointer on it shows the whole row, with the
hover's usual timing, each symbol where it would be drawn, joined to the
frame by a dotted leader, and selected on its own; a click on the frame
selects its symbol. A row whose first symbol finds no place either is
drawn as a moved row with its leader. The frame is drawn only while
*Constraints* is on.

A drawing tool's value fields (the sketch's value fields over the view)
sit on the dimensions of the geometry being drawn, and never cover that
geometry nor the pointer (mitcad#4283): a field whose box, with its buttons
and a few pixels of room, would cross the preview's curves or points moves
outward along its dimension's offset, away from what it measures, by at
most three field heights, and stays inside the view; the pointer comes
first, then the other fields, then the preview. A field moved off its
value leaves its dimension where it was and is joined to the value by a
leader: from the field's nearest edge, 1 px, dashed as construction, in
the preview's color (`SketchPreview`), the dimension's own; a field still
over its value has none. The fields stay opaque: no see-through box, so
that a typed value reads on any background. They are light (the roles'
light values on a near-white box) unless Preferences › Sketch › *Dark
value fields on a dark view* is on and the view's background is dark
(mitcad#5162): then a tool's fields, their name labels, the dimension
value editor and its R/Ø switch take the same roles' dark values on the
dark `Surface`, still opaque. The view's background decides, not the
app's theme. The overlay's drawn boxes (dimension texts, pills,
manipulator labels in `ViewInk`) stay light either way.

Sketch Dimension's value being placed (the preview's value box on the
pointer) never covers a second pick (mitcad#4689): while a point, a
curve, a body edge or vertex, a handle or a control polygon segment
(mitcad#4706) that the next click would take as the second entity lies
under the box with a few pixels of room, the box moves outward along the dimension's offset, off that geometry and a
small square round the pointer, by at most three box heights, and is
joined to the pointer by the fields' leader (1 px, dashed, in the
preview's color), which stops short of the pointer. A click that places
the value while the box is moved places it where the box is drawn; the
pointer still decides the dimension's kind and side. Over empty space
the box stays centred on the pointer, as before. The candidate stays
drawn in the hover color.

A value the user sets once has one sketch dimension label, also when
the sketch holds it with several dimensions: an Offset's distance
(Offset Position) is drawn once per distance, one label for One Side and
Symmetric and two for Two Sides, and editing that label edits the
Offset (mitcad#3468). Dimensions the user adds always keep a label each,
also when they share a value or a parameter.

A sketch command whose panel also takes the pointer in the view
(mitcad#2674, Trace Image: clicks, a dragged box, brush strokes) keeps its
settings in the panel and only places in the view; the view keeps its
pans, orbits and zoom. What the pointer has given is drawn over the
sketch in the sketch's own roles, never a color of its own: a path that
follows the pointer in `SketchPreview` (2 px), a brushed band in
`SketchPicked` see-through at the brush's width, a dragged box dashed in
`SketchGuide`, fixed points as `SketchPicked` dots. Backspace takes back
the last piece the pointer gave, Enter is OK and Esc is Cancel, as in
the drawing tools; what the command makes shows as its preview in the
sketch at once.

A sketch command that makes curves from other curves (Offset, mitcad#3860)
names what it makes with **Geometry Type**, a choice of **Normal** (the
default) and **Construction**, applying to the whole result, and whether
the result stays tied to its source with the check box **Constrain to
Source** (on by default; off, the result is ordinary editable geometry).
Construction in these inputs is the same flag that Construction (X) sets.
Project (mitcad#4700) names the type of its next picks with the same
**Geometry Type**; it is saved, and Construction (X) pressed while
Project runs changes it for that run, the panel showing the change.

A command panel's check box whose label is too long for the panel's width
beside the box (mitcad#4700: Project's *Project the Face's Edges into a
Sketch on a Face*) is a row across the panel whose text wraps under
itself at the panel's width (`InputDef::withWrappedTextBeside`); a click
on the text toggles the box, as on a check box's own text. The panel is
never widened for it, and the text is never cut. The box is centered on
the text's first line (mitcad#5437, [Alignment](alignment.md#18-alignment)).

A command panel's list of picks (an input of several picks) has a ✕
beside it, *Remove highlighted row from selection*, that removes the row
chosen in the list; it is enabled only while a pick's row is chosen and
disabled (the [disabled look](states.md#17-states)) otherwise, also beside a
target row's automatic scope, which is no pick (mitcad#5437). The ✕ on
the input's own line keeps *Clear the selection*. The list stays closed
until its ▸ (mitcad#4783) and closes by itself when its last pick goes.
For a command that applies each pick at once (Project, Intersect), the
pointer over a row highlights, in the hover's look, both the pick and
what that pick added to the open sketch, so that a projection lying over
its source still shows which row it belongs to.

**The Sketch Palette's sections** (mitcad#5804): its options are in
**Settings** (how new geometry is made, the sketch's kind, Look At),
**Show** (what the view draws) and **Snap to** (what a drawn point snaps
to besides the sketch's geometry), in that order, above the tools. Each
is a section of its own: in Floating it folds on its own by its heading,
in Docked it is a framed group box. Every check box in Show reads checked
= shown, and its label names what is shown without the word *Show* or
*Hide* (*Dimensions*, *Bodies*, *Above Sketch*); its accessible name keeps
the whole phrase (*Show dimensions*).

**Open Ends** (mitcad#5753, GitHub mitcad/Mitcad#1810), a check box of the
Sketch Palette's Show section, on a row of its own after *Points* and
*Profiles* with **Open ends: N** at the row's right while it is checked
(zero too), so that the count never makes the section taller. It marks
each open end of a profile curve with a hollow square
(`SketchOpenEnd`, 12 px across, a 2 px line, the same size at every zoom),
drawn over the curves, highlights and point markers: hollow, so that the
point and the curve under it show through, and the overlay takes no
clicks, so the point is picked, snapped to and dragged as without it. The
marks and the count are the model's one answer (`open_ends` of the
`sketch` query) and follow each edit, Undo and Redo; nothing is found
again while the view repaints. It stays as it was last set, also in the
next sketch edit and after a restart (mitcad#6296), is off until it is
first checked, and is independent of *Points* and *Profiles*.
