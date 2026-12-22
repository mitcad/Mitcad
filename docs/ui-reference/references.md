# External references, underlays, clipboard and constraints

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**Drafting external references and visibility states** (mitcad#4755).
External references keep the established drafting terms and steps:
**Attach External Reference** (`XATTACH`, `XA`) asks for the drawing
file, the reference type (*Attachment* or *Overlay*, Attachment the
default), the insertion point (0,0), the scale (1) and the rotation (0),
as Insert does; **External References** (`XREF`, `XR`) offers *Attach*
(the default), *Reload*, *Bind* and *Detach*, a reference by its name
(the only one offered as the default), Bind's type *Bind* (the default,
entries kept apart as `name$0$entry`) or *Insert*. A reference is named
after its file; its drawing's layers and styles show as `name|entry`, as
the people who draft know them. A file is typed as a path, relative to
the design's folder; the path is stored relative where the file is on
its drive. **Visibility State** picks a dynamic block's reference as a
block reference is picked, then offers the block's states as options,
the one it shows the default. The messages name the file or reference
as typed, never a handle.

**Drafting images and PDF underlays** (mitcad#5219). Images and PDF
pages keep the established drafting terms and steps, as external
references do, since the people who draft know them: **Attach Image**
(`IMAGEATTACH`, `IAT`) and **Attach PDF** (`PDFATTACH`) ask for the file,
for a PDF its page (1), then the insertion point (0,0), the scale (1) and
the rotation (0), as Attach External Reference does, with no dialog; a
file is typed as a path relative to the design's folder and named after
its file, as a reference is. **Image Clip** (`IMAGECLIP`, `ICL`) and
**PDF Clip** (`PDFCLIP`) pick the entity, then offer *New boundary* (the
default), *On*, *Off* and *Delete*; a new boundary is *Rectangular* (the
default) by two corners or *Polygonal* by points until Enter, and
*Invert Clip* turns the prompt from inside mode to outside mode before
the boundary is given. **Image Adjust** (`IMAGEADJUST`) asks Brightness,
Contrast and Fade in turn, 0 to 100, the first selected image's values
the defaults (no dialog with a preview); **PDF Adjust** (`PDFADJUST`)
offers *Fade* (the default, 0 to 80), *Contrast* (20 to 100) and
*Monochrome* (*Yes*, *No*). **Transparency** offers *On* and *Off*;
**Underlay Layers** (`ULAYERS`) offers the picked underlay's page layers
by their names, then *On* and *Off*. **Image Frame** (`IMAGEFRAME`) and
**PDF Object Snap** (`PDFOSNAP`) are drawing settings typed as their
numbers (0, 1, 2 and 0, 1), the prompt saying what each number means,
and run inside another command. Detach is External References' Detach,
by the image file's or page's name. A file not found is drawn as its
frame with its path written inside, and the drawing's import says how
many in words (*2 images' files were not found: they are drawn as a
frame with the file's path*), never as a handle.

Clipping, opening and editing a reference (mitcad#5215) keep the same
terms and steps. **Clip External Reference** (`XCLIP`, `XC`) selects
block references or external references, then offers *New boundary*
(the default), *On*, *Off*, *Delete* and *Generate Polyline*; a new
boundary on a reference clipped already asks *Delete old boundary*
(*Yes*, the default; *No* ends the command), then offers *Select
Polyline*, *Polygonal* and *Rectangular* (the default) with *Invert
Clip*, which switches the clip to keep what lies outside and says so in
the prompt (*Boundary to keep what lies outside*); a polygon is closed
by Enter. **Clip Frame** (`XCLIPFRAME`) is a setting, typed as its
number (0, 1, 2) as the classic variable is, transparent. **Open
Reference** (`XOPEN`, and *Open* in External References by the name)
and **Edit Reference** (`REFEDIT`) pick a reference as a block reference
is picked; on a nested reference they ask *Reference: the picked one or
one nested in it*, each offered by its name, the outermost the default.
**Close Reference** (`REFCLOSE`) offers *Save* (the default) and
*Discard*, as Close Block does. While a reference is edited, the rest of
the drawing is drawn faded as Edit Block draws it and is locked: it is
snapped to but cannot be selected, and a command that would change it
is refused in words, naming Close Reference; no extra marking or dialog.
A refusal names the reference and its file as stored (*site cannot be
edited in place: its drawing file plans/site.dxf is read-only.*); Save's
message names the file written and its `.bak`.

**Drafting measure and the clipboard** (mitcad#4750). The drafting
measures (Distance, Measure, Area) and List show their values as
Measure's panel does, as result rows over the command line (the main
value larger, one decimal axis, Copy on a row's right click), in the
drawing's units and formats, never in the design's units; List's
entities each a group titled by kind and layer (*Line on layer Walls*),
no handle in a text a person reads. The rows stay until another command
starts. The drafting clipboard follows the classic commands, since the
people who draft know them: **CopyClip** copies with the lower left
corner of the entities' extents as the base point, **CopyBase** asks for
the base point first, **PasteClip** asks where it goes. A layer, style
or block of the same name is the target drawing's (its own wins, nothing
renamed); a clip from a drawing in other units is scaled by their ratio.
A copy replaces what the system clipboard held, as any copy does; the
sheet's Copy and Paste of views and annotations are another thing and
stay as they are.

**Sketch and drafting copy both ways** (mitcad#4754). Geometry moves
between a sketch and a drawing with the copy and paste each already has,
as between two drawing programs: Copy in a sketch, then PasteClip in a
drawing; CopyClip or CopyBase in a drawing, then Paste in a sketch. No
button, menu row or dialog of its own. The clipboard holds the latest
copy of either kind, as any clipboard does. What arrives is plain
geometry, as a DXF file's import is: no constraints or dimensions, no
link back to where it came from. Into a drawing, construction geometry
and center lines go on a layer named `construction` and the rest on
layer `0`, the layers a sketch's DXF export uses, and a sketch's texts
come as their outlines; into a sketch, a drawing's texts come as sketch
texts and block references as the geometry they show. Units follow the
target: a sketch is in millimeters, a drawing in its own unit. What the
target has no place for (hatches, dimensions, leaders, construction lines
without end) is left out and counted in words in the paste's notice,
never refused silently; a paste with nothing left is refused in words.
A sketch's construction geometry and center lines come back into a sketch
as such (mitcad#5190), drawn so in the Paste preview with the sketch
tools' construction style; what decides is a mark they carry from the
sketch, never a layer's name, which is the user's to choose.

**The UCS icon** (mitcad#4902). Two axes 40 pixels long in the text's
role, `X` and `Y` past their ends, turned with the user coordinate
system: at its origin when the whole icon fits 12 pixels inside the
drawing area, else in its lower left corner, 12 pixels in (the UCS Icon
command's Corner always puts it there, Off hides it). A small square
where the axes meet marks the world's coordinates and a cross marks the
origin, so that a glance tells whether points are typed in the world's
and where they are read from. A sheet shows its paper space's icon, in
the ink, only while that UCS is not the world's: a sheet in the world's
coordinates looks as it did.

**Drafting constraints** (mitcad#4753). A drawing's constraints are drawn
as the sketch draws its own, since the same person reads both: each
geometric constraint's symbol (the sketch's strokes in the sketch's 15
pixel box, the guide's frame) beside each object it holds, the symbols
of one point in one row; each dynamic dimensional constraint as a
dimension of its objects in the sketch's dimension colors, its value
written *name=expression* (`d1=80`, `ang1=30°`, `d2=W/2`) in the
sketch's dimension box; the fully constrained entities in the sketch's
fully constrained color; a conflicting constraint, and every one of a
group that no longer holds on its geometry (an edit or a parameter
change it could not follow), in the error's frame and fill, with a
status line message saying so. All of them keep their size on the
screen and are never plotted; an **annotational** dimensional
constraint is drafting ink instead: drawn with its dimension style and
plotted. Their show and hide commands keep the established drafting
names, since the people who draft know them: **Constraint Bar** (Show
all, Hide all) and **Dynamic Constraint Display** (Show, Hide), saved
with the drawing. A click on a symbol or a value picks its constraint in
the selection's color, Delete deletes it, a double-click on a value edits
its expression in place, as a sketch's driving dimension is. The owner's
decisions of 15.12.2026: a new dimensional constraint is **dynamic** by
default (Convert makes a dimension an annotational one), and where a
dimensional constraint and a design parameter share a name, an
expression in the drawing means the drawing's constraint.
