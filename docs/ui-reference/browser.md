# Browser rows, links and markers

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**Browser rows** (mitcad#2223). A Browser row reads, from the left: its
component's color bar, the fold arrow, the **Show** eye, the icon, the
name (elided with "…" when the room ends, in full in its tooltip), then,
for a component, the **Activate** radio button and its design policy's
badge (mitcad#4042: Hybrid, Component, Assembly or Custom, told apart by
shape as well as word: solid, outlined, faintly filled, dashed; Preferences
› Browser and Timeline › Show design policy in the Browser, off by
default), for a board that Bend Board bent its **Flat** or **Bent**
badge (below), and after
them the Make tab's marker, the geometry link marker and the fx badge of a
row with expressions. Two
preferences under Browser and Timeline move the two controls: **Browser
Activate button** and **Browser Show eye**, each **Classic** (the places above,
the default in every layout and background) or **Right**: one column at the
right edge of the visible row, 8 px in from it, the same x on every row
whatever its depth or name, also with a horizontal scroll bar. When both
are on the right, the eye is left of the radio button, and every row keeps
the radio button's place so that the eyes line up. The name is elided a
gap before the column; the design policy's badge, a board's Flat or Bent
badge, the fx badge and the Make marker stay after the name. With the
Rows background every row's box reaches the column at the
card's right edge, and the card's width counts the column in.

**A bent board's Flat or Bent badge** (mitcad#6988, GitHub
mitcad/Mitcad#1986). The row of a body that is a board Bend Board bent
shows the shape the board has now, **Flat** or **Bent**, in the place, font
and pill of the design policy's badge, which a body's row never has: Flat
outlined, Bent faintly filled. It is a button: a click switches the board
to its other shape, as **Flatten Board** and **Bend Again** do, in one undo
step, and leaves the selection as it is; a double-click's second press does
nothing more. Its tooltip says the shape and what a click does (*Bent.
Click to flatten the board*, *Flat. Click to bend the board again*). A
switch the model refuses changes nothing and gives its reason, as any
refused command, and so does a click while a command or a sketch is open.
The badge follows the board at the timeline marker, also with Undo and
Redo: any other body, and the board while the marker is before its Bend
Board, has none. It gives way to the name: where the row would leave the
name neither all its letters nor eight of average width (a narrow Browser,
larger text), there is no badge, for either word alike, so that a click
never takes it away; nor is there one while the name is being edited. The
row's tooltip (*Board: Bent*) and its accessible description (*Bent*) say
the shape also then, and the row's menu has the switch. The badge takes no
keyboard focus: from the keyboard the two commands switch the selected
board. Logged as `Browser board badge <path> at x,y` with the row's other
parts, when the shape changes (`Browser board <path>: Bent`, `…: Flat`,
`…: none`) and when the badge is clicked (`Browser board click <path>`).

**The Browser's scroll bar** (mitcad#425, mitcad#5571). On its card
(the Card background, and every other list in a card) the vertical
scroll bar is at the card's right edge, inside the card's margins. With
the Rows background it is at the card's left edge, beside the rows'
start, next to the rows' boxes, on a box of the material of its own.
Either way it is
inside the card's rectangle and paints no track ([chapter 9](corners.md#9-corners)).

**Rows of things not modeled** (mitcad#5005). A design's purchased items
(grease, paint, fluids: rows of the Bill of Materials with no geometry) are
the Browser's last folder under the root, **Purchased Items**, apart from the
modeled parts. Each item's row has no eye and draws its name in
`TextSecondary`, the dim text of the role table, so that it reads as an
entry of the list rather than a part in the view; `TextHidden` stays for
what is hidden (an item whose quantity is 0) and `ErrorText` for an item
whose values cannot be worked out. The folder is there only while the
design has items. Another list of things the view does not draw follows the
same rule: its own folder at the end of the root, its rows in
`TextSecondary`.

**Rename's fx** (mitcad#3861). The rename editor of a component's row (an
occurrence's and the root's) and of a body's row has an fx button inside
its right end, the field fx icon (`formulaFieldIcon`, *fx* bold italic
in the text colour), as a value field's. Typing a name is the default and
names the row literally, taking a formula off. fx ends the editing
without a rename and opens the **Formula Editor** on the name's formula,
or on the name quoted as a text for a row without one; OK names the row
by it, and a formula the model refuses keeps the editor open with the
reason in a sheet. Its tooltip is *Name by a formula (fx)*, or *Edit the
name's formula (fx): …* with the formula. A row whose name is not its
formula's value now (it cannot be) says why as its editor opens, in a
tooltip under the editor that stays as the editor's own. No other row's
rename editor has fx.

**A linked component's row** (mitcad#3617). A linked component is never
activated in the design that links it, so its row (a linked design's
occurrence, or a component inside a design linked with its components)
shows its **Activate** radio button disabled, in the same place: a click on
it changes nothing and loads no file, and its tooltip names the file it is
linked from and the source commands its menu has (*part, linked from
part.mitcad, cannot be activated here; its menu has Edit in Place and Open
Linked Design*). With Preferences › Assembly › **Start Edit
in Place from a linked component's row** (off by default), the place shows
the **Edit in Place** button instead (the `edit` icon at the radio button's
size, tooltip and accessible description *Edit in Place*), whose click
starts Edit in Place, and a double-click on the row starts it too in a
design whose preset is Assembly (elsewhere a double-click renames, as on
any row). The row's menu has **Edit in Place**, then **Open Linked Design**
at the top, where Activate Component is on other rows, each once and each
only where it is available. Selecting the row loads nothing.

**An isolated component's or body's marker** (mitcad#3243, GitHub
mitcad/Mitcad#826; bodies mitcad#3604, GitHub mitcad/Mitcad#1213).
The row of an occurrence that is itself an item of Isolate (its row's
Isolate, Isolate Component, or one of the rows or picks the Isolate command
ran on) shows the filter icon (`filter`) at the row's icon size
immediately left of its eye, a gap between them, with the tooltip
*Isolated component*. The row of a body that is itself an item of Isolate,
by its body and the occurrence it was isolated in (Isolate in the view's
menu on a face, an edge, a vertex or the body, the body's row, the
command or a key, alone or with other bodies), shows the same marker with
the tooltip *Isolated body*; the same body in another placement, a body
shown only because its occurrence is isolated and an occurrence shown
only because it holds an isolated body have none. In Classic it
has a slot of its own before the eye: while anything is isolated every
row with an eye keeps that slot, marked or not, so that the eyes stay in
one line down the tree (a column of eyes that jumps on one row reads as a
fault, and a click aimed down it misses); all of them move by the slot
together when Isolate starts and back when it ends. On Right it is the
column's leftmost part on that row only, the eye column stays where it
is, and the name is elided a gap before it. It follows the isolation's own items,
not what the view shows: it stays while the row's eye is off or a hidden
parent hides it, and a row that Isolate shows only through a parent, a
child or a body of its own has none; each occurrence of a component is
marked on its own. It goes with Unisolate and comes and goes with Undo
and Redo, as the body's does. Its color is the accent (Colors, 11: what is chosen and acts
now), every stroke of the icon in it (on a row the Docked style
highlights, the highlighted text's color), not red: the status hues are
reserved (Colors, 1), and the marker is no error. It is not a button: a
click on it is a click on the row; the eye beside it keeps its place to
click. Logged with the row's other parts (`Browser isolated marker <path>
at x,y`, and its, the eye's and the name's spans) and when it comes and
goes (`Browser isolated marker <path>: shown`, `…: hidden`).

**An unselectable body's or sketch's marker** (mitcad#3244, GitHub
mitcad/Mitcad#830). The row of a body or a sketch whose **Selectable** is
off (a checkable entry of its row's menu, checked while the view picks
it; per occurrence, so of two occurrences of a component only the row
used is marked) shows the crossed pointer (`select-off`) in the isolated
marker's place and by its rules: the row's icon size, immediately left
of its eye, the slot that every row with a Classic eye keeps while any
row has a marker (an isolated component's or an unselectable item's),
the column's leftmost part on Right, the accent color, not a button.
Its tooltip is *Not selectable in the view*. It follows the item's own
state, not its eye: it stays while the eye is off. A placed component's
row (mitcad#3292, mitcad#5140) follows what its occurrence places: the
same marker while its own **Selectable** is off (*Not selectable in the
view*) or while anything inside it is not selectable, a body, a sketch
or a component in it at any depth (*Something in it is not selectable in
the view*), also while the row is collapsed; its **Selectable** entry is
then unchecked, a plain unchecked state, not a third one. Logged as `Browser
unselectable marker <path> at x,y` with the spans, and `Browser
unselectable marker <path>: shown`, `…: hidden`.

**Both markers on one row** (mitcad#3604). A body or a placed component
that is isolated itself and not selectable shows both: the filter stays
nearest the eye, a gap left of it, and the crossed pointer a gap further
left, each with its own tooltip; neither replaces the other, and the eye
keeps its place to click. In Classic, while any row has both, every row
with an eye keeps two slots, marked or not, so that the eyes stay in one
line; back to one slot (or none) when no row has both any more. On Right
only that row gives the room, both markers are the column's leftmost
parts on it, the eye column stays where it is on every row, and the name
is elided a gap before them. Each marker's tooltip is logged with the
row's parts (`Browser isolated marker <path> tooltip "Isolated body"`,
`Browser unselectable marker <path> tooltip "Not selectable in the
view"`).

**A geometry link marker** (mitcad#3288, GitHub mitcad/Mitcad#969). A row
at either end of a direct geometry reference between components (a
sketch on another component's face, a linked projection, a linked
datum or input; the model's `geometry_links`) shows two chain links
(`component-link`) after its name, after the Make tab's marker and before
the fx badge, three quarters of the row's icon size, drawn as the icon is
(not the accent: it is information, not a state that acts); one marker per
row however many links it has. It is not a button. Its tooltip lists every
counterpart on a line of its own, *Uses Extrude1 in Bracket:1* on the
using feature's row and *Used by Sketch2 in Plate:1* on the used one's,
each occurrence by its row names from the top (`Frame:1/Bracket:2`), so
that repeated names are told apart. Each end marks its feature's rows at
its own occurrence only (in every arrangement: under a sketch, in the
Features folder, as a sketch under a feature); where the arrangement gives
the feature no row, its representative carries the marker and the tooltip
names the feature (*Fillet1 is used by Sketch2 in Plate:1*): the body the
reference names, else the bodies the feature made, else the occurrence's
row. The native macOS outline shows the same marker with the same tooltip
(`MITCADLinkMarker`). Logged as `Browser geometry link marker <path> at
x,y` with the row's other parts and, when they change, as one line
`Browser geometry links: <path>: <line>; <line> | <path>: …` (`none`
without any).

**The Browser's fold control** (mitcad#3257). A Browser row with rows
under it folds and opens by a control wider than its arrow, without a
wider indentation: the 16 px step the arrow is centred in, as high as the
row, and the half step before it, which is blank on that row (its
parent's level): 24 px in all, clipped at the view's edge (the top row's
has no room before its step). A single press there folds or opens that
row once, with or without a modifier, and selects nothing; a quick second
press is a press of its own (the row folds back), never the row's
double-click. While the pointer is on the control it shows as a flat
button's hover ([States](states.md#17-states): the text color at about 8 %, the
control radius) in exactly the rect a press takes, in either layout, at
every row spacing and Interface size; nothing else moves. A leaf row has
neither an arrow nor the control: a click before its icon selects it, as
before. The row's context menu has **Expand** (folded) or **Collapse**
(open) for that row alone, just before Collapse All; a leaf row's has
neither. With the Browser focused and no name being edited, `+` (also
where it needs Shift, and the keypad's) opens and `-` folds the current
row before any shortcut of the window takes the keys; the Left and Right
arrow keys still do as well. The Browser logs the control's area (`Browser
fold area <path>: x,y w x h, step s`), a place on its added half step
(`Browser fold edge <path> at x,y`), the rect it is painted in while the
pointer is on it (`Browser fold hover <path>: x,y w x h`), and every row
opened or folded (`Browser row expanded: <path>`, `Browser row collapsed:
<path>`).
