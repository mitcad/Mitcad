# Pointers, snap markers and previews

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**The 3D view's pointer** (mitcad#3368): the system's own by default,
also while a sketch is edited and while a sketch tool runs (mitcad#4442:
the sketch editor's pen and the sketch tools' precision cross are
preferences, both off by default; never Qt's own crosshair, which can be
large enough to hide what is drawn).
Preferences › Display › High-contrast pointer draws it from the roles,
not a role of its own and no third-party artwork: the accent (`Action`'s
light value, the same on every view background, since the pointer passes
over light and dark alike) as its color accent, the precision cross's
dark ink (#1b1e23) as its outline and an opaque white halo outside that,
so that one of the two edges reads on any background and over the
selection's blue. The idle arrow is a compact arrow filled with the
accent; the sketch tools' precision cross keeps its layout, hot spot,
snap square and badge, each arm an accent core in the dark rim and the
halo. Both keep their hot spots, are drawn at the screen's device pixel
ratio and follow the system's pointer size; the hand, the move cursor and
the pointer outside the view stay the system's
([app/COMMANDS.md](../../app/COMMANDS.md), "The high-contrast pointer").

**The sketch editor's pen** (mitcad#3609): with its preference on, while
a sketch is created or edited, the 3D view's idle pointer is a small pen
instead of the arrow, with either value of High-contrast pointer; a
sketch tool's pointer, the hand and the move cursor come before it, and
the arrow comes back when the sketch is finished or cancelled. It is MitCad's own drawing
in the sketch pencil's style ("11. Icons"): its body in the sketches'
violet (`SketchAccent`'s light value, the same on every view background),
the cross's dark ink as its outline and lead, the sharpened wood white,
and the pointer's white halo (85 %; opaque and wider with the
preference). Its tip is the hot spot; it is drawn at the screen's device
pixel ratio and follows the system's pointer size
([app/COMMANDS.md](../../app/COMMANDS.md), "The sketch editor's idle pen").
The pen is a preference of its own, *Sketch pen pointer* on the Display
page of Tools › Preferences, beside High-contrast pointer (mitcad#3911),
off by default since mitcad#4442: off, a sketch being edited keeps the
idle arrow of the contrast High-contrast pointer chooses; the sketch
tools' pointer, the hand and the move cursor do not change with it. The
sketch tools' precision cross (mitcad#3) is the preference beside it,
*Sketch precision cross*, off by default too (mitcad#4442): off, a running
sketch tool (2D or 3D) and image calibration keep the idle arrow of the
chosen contrast, and what the cross carried is drawn beside the arrow by
the sketch overlay (the tool's badge and a mode's badge, "A mode at the
pointer"; the snap by the overlay's marker, "Sketch snap markers"). The
settings are independent: one chooses the contrast, the others whether
sketching shows the pen and whether a tool shows the cross
([app/COMMANDS.md](../../app/COMMANDS.md), "Sketch pen pointer" and "Sketch
precision cross and thin snap markers").

**A mode at the pointer** (mitcad#3652): a mode that changes what the
next pick makes is shown at the sketch tool's pointer as a second badge
beside the tool's badge (at the precision cross, or beside the arrow with
the cross off, below), never by recoloring the pointer or replacing the
tool's icon. At the precision cross the cross, its hot spot, the snap square and the tool's badge stay as
they are, and the picture grows to the right only. The badge reads by
its shape and a dark edge, with color only as the third cue: an opaque
white plate in the cross's dark outline (#1b1e23), its mark drawn with a
dark rim under the mode's role color, so that rim and plate, and rim and
color, are each at least 3:1 (rule 5) on light and dark scenes, the same
with either High-contrast pointer setting. Construction (X) is the first:
construction geometry's broken diagonal in `SketchConstruction`, shown
only while the running tool's new geometry follows the mode
([app/COMMANDS.md](../../app/COMMANDS.md), "Construction (X) at the sketch
cursor"). With Sketch precision cross off (its default, mitcad#4442) the
tool's badge and the mode's badge are the same plates, drawn by the
sketch overlay beside the arrow: above right of its hot spot, which is
clear of the arrow's picture (below right of its tip, at the system's
pointer size) and of what is already drawn near the pointer (the typed
values and the auto constraints' marks below right, the inferred
constraint's glyph above left, the 3D sketch's hover text below right).
A new thing near the pointer keeps clear of them in turn.

**Sketch snap markers** (mitcad#4442): where a sketch tool's pick snaps,
the overlay marks the snap with a thin marker in `Handle`: a 1 px line at
device ratio 1, the line scaled with the ratio, on whole pixels, so that
what is under it stays visible. All markers are of one scale, about 19 px
across, and are told apart by their shape: a square centred on a point
(a sketch point, the origin, a body vertex, a section curve's end); a
small x on a curve (a sketch curve, a body edge, a section curve, one
alignment guide); an x inside the point's square at an intersection
(also where two alignment guides cross); a circle with a small cross for
a centre; a triangle for a midpoint (the constraint tools' midpoint cue
is the same triangle); a diamond for a quadrant. The 2D drafting snaps
(mitcad#4738) add their own of the same scale and line: a circle under a
line touching it for a tangent point; a right angle's sign for a
perpendicular foot; a circle with an x for a node (a point entity); two
overlapping squares for an insertion point; an hourglass for the nearest
point; two slanted parallel lines for parallel. The 3D sketch marks its
snapped source and next point with the same square. The small square in
the precision cross's gap is the cross's own and stays as it is. A new
snap kind takes one of these shapes or a new one of the same scale and
line, added to `sketch/SnapMarkers.hpp` and this list.

**Drafting snaps and tracking** (mitcad#4738): while a 2D drafting command
asks for a point, the drawing's view marks where a click lands with the
snap markers above, in `Handle`, at the snapped point, not at the
pointer. Beside it, above right, a short hint on a light plate names the
snap ("Endpoint", "Intersection") or the guide with its distance and
angle in the drawing's own formats ("Polar: 100.5000 < 0°"); the hint is
the only text, and it goes when nothing snaps. A guide (polar, ortho,
tracking, an extension) is a dotted 1 px line in `Handle` from where it
starts through the point; each acquired tracking point is a small cross
of the same line. The aperture is 10 px whatever the zoom; a pointer at
rest on a snap point for 0.4 s acquires it, and resting on it again
releases it. Nothing else follows the pointer: no tooltip box, no
coordinates at the pointer (they are the command line's). The hint's
wording (the snap's name) and the 0.4 s are the owner's decisions of
14.12.2026.

**Drafting previews** (mitcad#5542): while a 2D drafting command runs,
the drawing area it runs in (the Model tab or the sheet's paper space)
draws what the next click would do, following the snapped pointer, under
the snap's marker and hint and over the drawing; never in a print.

- **The rubber band**: a step with a base point (the prompt's `base`: a
  line's last point, Move's base point, a circle's center, a second
  point's first) draws a dashed 1 px line from it to the snapped pointer,
  at once with each move, as the sheet's placing previews draw theirs.
  A step without one draws none.
- **What the step makes** (the model's `drafting_preview`, asked after
  each snap answer): the entities it would add and the new form of those
  it would change are drawn in `SketchPreview` (the drawing tools'
  preview, its variant by the background drawn): lines 1.5 px whatever
  their line weight, fills see-through, texts in their font. The present
  form of what it would change or remove is painted over in the
  background, see-through, so that it shows dimmed: the result reads at
  once, the entity it replaces still placed.
- **An entity step** (Trim's object, a dimension's line, Fillet's second
  object) previews the result for the entity a click would pick under the
  pointer; nothing under it, nothing previewed.
- **The object a click takes** (mitcad#5562): at a step that takes
  objects of some types (a dimension's line, arc or circle; also Linear's
  and Aligned's first extension line origin, a point step that takes the
  object clicked away from any snap point near the pointer) the object a
  click would take is drawn under the pointer in the hover color, a
  3 px line whatever its line weight, a polyline's side alone where the
  step takes a side; a snap point near the pointer shows its marker
  instead and the click gives the point. Shift held, or the object snaps
  off, keeps a plain point and highlights nothing. The prompt names both
  ("First extension line origin or pick an object").
- **Never in the way**: the model is asked at most once a frame, after the
  moves waiting, and an answer for a pointer or a step no longer current
  is dropped. A step that refuses the pointer, a command without a
  preview (Plot, Write Block, the clipboard, the references' and images'
  attachments) and a point modifier taking its points show the band
  alone; nothing is said of it, the command line says why at the click.
  A new step, Esc, the command's end and the pointer leaving the area
  clear the preview.

**Drafting snap toggles** (the owner's decisions of 14.12.2026): the
running object snaps, ortho, polar tracking and object snap tracking are
turned on and off by **F3**, **F8**, **F10** and **F11**, the keys of the
established drafting programs, and by four checkable status buttons,
**Snaps**, **Ortho**, **Polar** and **Tracking**, in a row under the
drafting command line (in both layouts: the drawing's own status row,
not the window's). A button is checked while its toggle is on; its
tooltip names its key. The keys hold while a drafting space has the
keys (the sheet, the Model tab's drawing area, the command line) and
take the key from the window there: F11 is Full Screen everywhere else,
and Shift+F10 stays the context menu's. A toggle is the drawing's
setting (`drafting_snap_settings`, one undo step), saved with it; turned
while a drafting command runs, the command goes on, and its step joins
that command's one undo step. On macOS, where the function keys are the
system's by default, the keys need Fn as the system has it; the buttons
do the same.

**Move cursors** (mitcad#3347): what moves a piece of the interface
itself (the orientation cube's handle) shows the system's
open hand while it can be grabbed and the closed hand while it is
dragged; Space held over the cube's corner shows the open hand too. The
move cursor (four arrows) stays for moving model objects in the view (a
body a drag would move, mitcad#150), and the resize cursors for a
boundary that is dragged.
