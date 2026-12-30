# Text, hatches, regions and blocks

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

> Proposed or unsettled choices here are local observations pending review.

**Drafting texts** (mitcad#4744). Texts, multileaders and tables are
written through the drafting command line in the established drafting
steps (Text: start point, height, rotation, a line at a time; Multiline
Text: two corners; Multileader: arrowhead, landing; Table: corner,
columns, rows, cells), so that those who draft find them where they
expect them. Where a command asks for a text of more than one line
(Multiline Text, Multileader, Leader, Edit Text), it is typed **in
place**: a frameless field over the drawing area at the last click, in
the theme's input colors, its text all selected, Enter a new line,
Ctrl+Enter (Cmd+Return on macOS) or a click elsewhere giving it, Esc
leaving it and ending the command; its tooltip says these keys. A
single-line text and a table's cells are typed on the command line. A
double-click on a drafting text edits it in place (the same field); a
double-click elsewhere keeps its meaning. A text style's settings are
the established ones (*Font*, *Height* with 0 for each text's own,
*Width factor*, *Oblique angle*, *Current*), offered as the command's
options; formatting inside a multiline text is set with the editor's
formatting toolbar and keys, or typed as its codes. A multiline text in
the in-place field is shown **as it is drawn** (mitcad#5222): its
paragraphs' alignment, indents, tab stops and spacing, its spans' fonts,
heights, colors and lines, its stacks as their parts; what is typed
takes the format where the caret is, and codes typed in the field stay
codes. Multiline Text's options are the established command's, in its
order, at both corner prompts: *Height*, *Justify*, *Line spacing*,
*Rotation*, *Style*, *Width*, *Columns*; their choices keep the
established names (*Top left* … *Bottom right*, *At least* and
*Exactly*, *Dynamic*, *Static* and *No columns*, *Auto height*). A
multiline text's line spacing, background mask and columns are rows of
the Properties palette under its established labels (*Line Spacing
Style*, *Line Spacing Factor*, *Background Mask*, *Mask Offset*,
*Columns*, *Column Count*, *Column Width*, *Gutter Width*, *Column
Height*), typed as the palette's other rows. They are set there, the
line spacing and the columns by Multiline Text's options too, and have
no control in the formatting toolbar, whose *Line Spacing* is the
selected paragraphs'. The **formatting toolbar** (mitcad#5248, owner
22.12.2026) stands above the multiline text being edited, inside the
view, in one line or wrapped by its groups. Its groups are the letters'
font, height and color; bold, italic, underline, overline, strikethrough
and stack; and the paragraphs' alignment, list and line spacing, with
the symbols. Ctrl+B, Ctrl+I and Ctrl+U (Cmd on macOS) set bold, italic
and underline; a stack has its button and no key. There is no ruler, and
no window of its own for the background mask.

**Drafting hatches** (mitcad#4746). Hatch and Gradient follow the
established drafting programs' terms, as the people who draft know
them: the prompt *Pick an internal point* with the options **Select
objects** (and back with **Pick internal point**), **Pattern**,
**Scale**, **Angle**, **Spacing** and **Double** for user-defined lines,
**Islands** (Normal, Outer, Ignore) and **Associative**, an option named
for what it does now (*Not associative* while the hatch is associative).
Pattern names are the standard ones (`ANSI31`, `ISO02W100`, …), typed in
any case. A new hatch is associative, `ANSI31`, with normal islands, and
goes behind the entities of its space; a gradient's default colors are
the drawing's blue and yellow (color indexes, drawn as the drawing's
colors are, never as literals in the view). A point outside every
closed area is refused in words, naming no entity or coordinate. The
settings start again with each run of the command.

**Drafting regions** (mitcad#5218). Boundary, Region and the region
booleans keep the established drafting terms and steps, since the people
who draft know them: **Boundary** (`BO`) asks *Pick an internal point*
as Hatch does, with the options **Object type** (*Polyline*, the
default, or *Region*) and **Islands** (*Detect*, the default, or
*Ignore*); each point adds its objects, Enter ends. **Region** (`REG`)
asks *Select objects* and erases the objects it turns into regions.
**Union** (`UNI`) and **Intersect** (`IN`) ask *Select regions*;
**Subtract** (`SU`) asks *Select regions to subtract from*, then *Select
regions to subtract*. The result goes into the first region selected.
What a command made is said after it in a short note (*Boundary made 2
regions.*, *2 regions made. 1 object forms no closed loop.*); a point
outside every closed area, another entity than a region and an empty
result are refused in words, naming no entity or coordinate. The made
objects take the current layer and properties; the settings start
again with each run.

**The drafting blocks** (mitcad#4747). Blocks keep their established
drafting terms and steps, since the people who draft know them: *Block*,
*Insert*, *Insert Array*, *Attribute Definition*, *Edit Attributes*,
*Explode*, *Edit Block* and *Close Block* (Title Case command names, the
classic aliases beside them). A block is edited in place: the reference
it is opened through is hidden, everything else in the space is drawn
faded as a locked layer's (no color or frame of its own), and Close
Block's choice is *Save* or *Discard*, Save the default. Explode keeps
what the reference looked like (values become texts) rather than giving
back the attribute definitions. A block reference is picked by a point
anywhere in its extents, the topmost reference there.
**Write Block** (`WBLOCK`, `W`; mitcad#5223) keeps the established
steps on the command line: the source (*Block*, *Objects* the default,
*Entire drawing*), for objects the base point, the objects and what
becomes of the originals (*Retain* the default, *Convert to block*,
*Delete from drawing*), then the file and the DXF version (the
drawing's own the default); an existing file is replaced only after a
*Yes* (*No* the default, asking for another name). Its Drawing tab
entry, **Write Block…**, sits beside **DXF with Model and Layouts…** in
the Export group and runs the same command line steps, the file asked
for in the system's save dialog with the DXF versions as its file types
(see "A file's form in its save dialog"), the dialog's own replace
question standing for the command's. Whether the source is offered in a
dialog of its own is not settled (asked from the owner in mitcad#5223);
until it is, there is none.
**Insert Block** (mitcad#5810): the ribbon's Insert (Blocks group) opens
a chooser before the command line's steps, as a block is picked by its
name: the drawing's blocks by name with their descriptions (anonymous
blocks and external references not offered), a *Filter* field above the
list, and the buttons *From File…*, *Insert* (the default;
a double-click does the same) and *Cancel*. From File… lists a `.dxf`,
`.dwg` or `.mitcad` file's blocks in the same list, a design's under
each of its drawings, the dialog starting in the design's project
folder. The block chosen is given to the command line's Insert as typed,
which asks the insertion point next; Esc or Cancel changes nothing. The
typed `I` keeps its Block name prompt (no chooser).
