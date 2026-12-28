# Plotting, cleanup, recovery and curve editing

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**Plotting to a printer** (mitcad#4756). Plot keeps the established
drafting command, since the people who draft know it: **Plot** with the
classic alias *PRINT*, asking *Sheets to plot* with **Current** (the
sheet shown, the default: Enter plots it) and **All**; the Model tab
offers only All, since its drafting is plotted through the sheets'
viewports. It opens no dialog of its own: the system's print dialog
chooses the printer, the copies and the pages, as File › Print… does,
starting on the first sheet's plot paper, and each sheet is printed as
its page setup plots it (plot style table, line weights, paper, turns,
fit). A sheet fitted to its paper is fitted within the printer's
printable area, centered there, so that nothing of it falls in the
margins the printer cannot print on; a sheet at 1:1 stays at its size
from the paper's corner, as a 1:1 plot must. The status line says what
was plotted on how many pages, with what the plot could not do (a plot
style table not there) in words. A UI test never reaches a printer:
`MITCAD_TEST_PRINT_PDF` writes a PDF file in place of the dialog.

**Page setup and plot styles** (mitcad#5225). A sheet's plot settings
are rows of the sheet's panel after Template, as the panel's other
input rows (Title Case labels, a choice box for a list, a check box for
a switch), with the established drafting names, since the people who
draft know them: **Page Setup** (only when the file has page setups),
**Plot Style Table** (*None* first, the drawing's tables, MitCad's,
then *Load…*, which asks for the file in the system's open dialog),
**Plot with Plot Styles**, **Plot Line Weights**, **Scale Line
Weights**, **Display Plot Styles**, and **Current Plot Style** only in
a drawing of named plot styles (ByLayer, ByBlock, then the styles). No
heading of their own: they are the sheet's settings, as Size and Scale
are. Each change is one command and one undo step, run after the
choice's signal; a table that does not fit the drawing's plot style
mode is a warning in the status bar, in words. The mode is converted on
the command line with the established command, **Convert Plot Styles**
(`convertpstyles`, no short form: none is established): a
color-dependent drawing asks for the color-dependent table whose colors
become the named styles, without a default (the choice changes the
drawing's every layer); a named drawing asks whether to convert back,
No by Enter, as a command that may change much of a drawing does.
**Plot Style Tables…** (the Drawing tab's Sheet group) and *Edit…*, the
last of a sheet's Plot Style Table choices, open the Plot Style Table
editor on the table the shown sheet plots with. The table is chosen on
top, with New Table… beside it and its description below. The table's
styles are listed on the left, by color or by name, with Add Style…,
Rename… and Delete Style under the list; the chosen style's settings are
on the right. A narrow window stacks the styles above the settings, which
scroll. Each change is one command and one undo step, run as it is made,
so the editor ends with Close; Save As… writes the table's file. A refusal
is said in the editor's own message line.

**Purge, Audit and Overkill** (mitcad#4757). The cleanup commands keep
the established drafting names and their short form (`PU`), since the
people who draft know them, and say what they did twice: the report
over the command line, one row per kind of entry or defect with its
count, and a sentence on the line (`Purged 3 unused items.`). A defect
Audit finds is named by what is wrong, in words (*Entities on a missing
layer*, *Blocks holding themselves*), never by an id or a handle; the
rows say `2 found`, `2 fixed` or `2 found, 1 fixed`. A command that may
change much of a drawing asks first and its default changes nothing:
Audit's `Fix the defects found?` is No by Enter, so that the check
alone is one Enter away. Purge's default (All) purges the named entries
only; zero-length geometry and empty texts are erased only when picked,
since they are drawing content, not definitions.

**Recover** (mitcad#5229) keeps the established drafting command,
**Recover** (`recover`, no short form: none is established). A `.dxf` or
`.dwg` file that File › Open cannot read is not said in an error dialog
but asked about once, as a Question dialog: its title the command's name
(*Recover*), its text *Could not open <file>.*, its informative text the
reader's reason as a sentence (*The file is damaged: <reason>.*, without
the line or offset where it was found, which goes to the log), then what Recover does and that the file itself is not
changed; its buttons the action's word, **Recover** (the default), and
**Cancel**. Recover never writes the damaged file: the result is a new
design as File › Open makes one. What was mended is said once as a status
line warning, the entities read, each kind of repair with its count and
Audit's fixes in words (*1 section closed where it broke off*), never a
line, a handle or an offset; where each fault was goes to the log and to
agents only. A Recover that fails is an error dialog, *Could not recover
<file>:* with the reason.

**Drafting dynamic block values** (mitcad#5191). **Dynamic Value**
picks a dynamic block's reference as Visibility State does, then offers
the reference's parameters that can be set by their labels as the block
shows them (*Door Size*, *Hinge*), the first one the default, then asks
for the value under the parameter's label: a distance with a list of
values offers the list as options, the value the reference holds the
default; one without a list takes a distance typed or measured, the
value it holds the default; an XY parameter asks for its horizontal
distance, then its vertical one under its own label; a flip offers its
two states by the names the block gives them (*Not flipped* and
*Flipped* when it gives none), a lookup parameter its rows, a visibility
parameter its states. A value the block does not take, and a parameter
the block's constraints drive in a form MitCad does not solve, are
refused in words naming the parameter by its label, never by its id or
handle. The command has no short form of its own: no established one
exists for this step. The same values are set by the reference's own
grips (above, mitcad#5230).

**Drafting Edit Spline** (mitcad#5220). **Edit Spline** keeps the
established drafting command, its short form (*SPE*) and its steps,
since the people who draft know them. *Select a spline* is a selection
step of one entity, as Edit Text's is, so that a spline selected before
the command is taken. Its options are menus of links, each a step of
its own whose Enter is **Exit**, which goes back one menu (the spline's
options end the command): the spline's (*Spline option*: Close or Open
as the spline is, Join, Fit data only for a spline with fit points,
Edit vertex, Method, Convert to polyline, Reverse, Undo, Exit), the fit
data's (*Fit data option*) and the control points' (*Vertex option*). A
step that walks a spline's points one by one (Move, Weight) starts at
the first, offers **Next** (Enter), **Previous**, **Select point** and
**Exit**, and draws the rubber band from the point it is at. A step that
repeats (Add, Delete, Kink) takes one point a value until Enter.
**Undo** is the command's own option, the last edit of this command
taken back (typed `U`: an option of the step comes before Back); the
whole command stays one undo step. **Method** offers Fit and CV as the
Spline command's Method does. A selected spline shows its fit points'
grips when it has fit points, else its control points'; no grip menu
switches between them, since the conventions have no grip menu.

**Drafting Edit Polyline** (mitcad#5221). **Edit Polyline** keeps the
established command's name, short form (`PE`) and steps, since the
people who draft know them: a polyline picked (a line or an arc picked
is offered to become one, Yes the default), or Multiple; then its
options as links, each done at once, until Enter: Close or Open, Join,
Width, Edit vertex, Fit, Spline, Decurve, Ltype gen, Reverse and Undo
(shown once there is an edit to take back). Edit vertex marks its
current vertex in the drawing area with a square in the **hover color**
(no own color), Enter going to the next vertex as the established
default; Break and Straighten mark the vertex they go to the same way
and work with Go. An option written in the classic form with its key
letter in capitals (*eXit*) is typed by that letter (`X`) as well as by
the beginning of its name. Values the established command keeps as the
drawing's variables (the spline type, the spline segments) stay the
drawing's (`$SPLINETYPE`, `$SPLINESEGS`): the command does not ask for
them. A polyline's grips offer their established options as the hot
grip's options on the command line, beside the grip modes (Enter still
cycles the modes): a vertex grip Add Vertex and Remove Vertex, a
segment's middle grip Add Vertex and Convert to Arc or Convert to Line;
there is no grip menu.
