# Model space, views and backgrounds

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**The Model tab** (mitcad#4737; the owner's decisions of 14.12.2026). A
drawing's model space is shown by **Model**, the first tab of the sheet
tab bar, before the sheets' tabs, as established drafting programs have
it (the current tab while the model space is shown; a sheet's tab shows
the sheet again), in the sheet's place. It has no menu and is never
dragged; a sheet's tab dragged before it moves its sheet first among the
sheets, and the Model tab stays first. Its drawing area moves as the sheet does,
with no gesture of its own: the wheel zooms about the pointer, a drag
with the middle button pans, Home shows the extents; the drafting
command line's Zoom and Pan do the same, and on a sheet act on the
sheet. It has the sheet's background round the paper (light or dark with
the theme), the drawing's colors, entities without one in the theme's
ink, the drawing's grid only while Snap to Grid is on (points only where
they are 6 pixels apart or more, as the sheet's), and the pointer's
coordinates in the drawing's units and precision at its lower left (the
owner's decision of 14.12.2026), in the window's text color (in the current
user coordinate system); the UCS icon; nothing else is drawn over it but the
snap and what the drafting selection below draws.

**The Model tab's ribbon** (mitcad#5348; the owner's decision of
16.12.2026). While the Model tab is shown, the toolbar panel shows the
drawing's **Drafting** tab in the Drawing tab's place, alone as the
Drawing tab is; a sheet's tab brings the Drawing tab back at once. Its
groups: Close Drawing (as on the Drawing tab, first), **Draw**,
**Modify**, **Annotate**, **Layers**, **Blocks** and **Output**; no sheet
tool (Sheet, views, viewports, Print) is there, except **Plot to Sheet**,
Output's one button (mitcad#5584): it starts on the Model tab (the area
is picked there) and ends on a sheet, so it is the Model tab's; its
counterpart on a sheet, Model Space View, is the Drawing tab's (Create
group). A button runs its drafting
command on the command line as the command typed does, and its tooltip
names the command's alias in brackets ("(alias L)"). A command of both
tabs (Close Drawing, Write Block…) is the Drawing tab's, repeated here.
The groups' main commands are buttons, the rest rows of the group's menu,
so that the tab fits a 1024 px window with its labels; the dimensions are
one split button (Dimension, its ˅ the other kinds), and the current
layer is an icon button with ˅ listing the layers (no drop-down list on
the ribbon).

**Sketch Mode on the Model tab** (mitcad#5926), the one exception to the
Model tab's ribbon above: the Draw group's last button, **Sketch Mode**,
shows the **Sketch Mode** tab in the Drafting tab's place, alone as that
tab is, with the Design sketch's tools under its group names and in its
order: **Create** (Line, Rectangle, Circle, Arc and Dimension), **Modify**
(Trim and Offset as buttons, the rest in its menu), **Constraints** (the
common ones as buttons, the rest in its menu) and **Finish Sketch** last,
which shows the Drafting tab again. Drafting is the default: a drawing
opens with it, and a sheet's tab ends Sketch Mode. The drawing and modify
tools are the Drafting tab's commands, repeated; every tool runs on the
command line as the Drafting tab's buttons do. The tooltip of a tool that
starts a command with its option chosen (a constraint's kind) names no
alias.

**A model space view on a sheet** (mitcad#5584). Placing one (Plot to
Sheet, Model Space View) runs on the command line as a drafting command
does (its prompts, options, typed points and the drafting snaps; Esc
changes nothing) while the panel shows the same choices (Area, Sheet,
Size, Scale); the frame and the model in it follow the pointer as the drafting
previews do (the sketch preview's color, the frame dashed). The panel
says the step under way in plain words above its rows, numbered ("Step
1 of 4, Area: …", in DemiBold as a required pick's prompt), and lists the
steps in order under them (mitcad#5593). A step the user can skip has a
default that does the whole job: Plot to Sheet's area is the whole
drawing (*Extents*) unless picked, and going to a sheet (its tab, a
click on it, the panel's Sheet) before picking takes it and starts
placing there, the status line saying so; a click is never only
answered with where to click instead. A scale never crops what was
chosen: the frame is the area (Model Space View: the whole drawing) at
that scale, placed where the user clicked; only the frame's handles
crop, on purpose. Its scale is
chosen from one list wherever it is asked (Fit first, named for what it
fits into: "Fit to the Sheet", "Fit to the Frame"; then 1:1 to 1:1000,
2:1, 5:1; any ratio typed). Selected alone, the view's frame shows eight
square handles that resize the frame (the model stays where it is on the
sheet); its frame itself moves as a view does. Its panel's *Show Frame*
check box (mitcad#5813, on by default) hides the frame's outline on the
sheet and in what is printed or exported; a hidden frame is drawn on the
screen only, a thin line in the selection color while its view is
selected (with its handles) and in the hover color while the pointer is
over it, so the view can always be found, moved and resized. A double-click inside it
enters the view: the frame is drawn in the selection color, the wheel
zooms and a left drag pans the model in it (drawn at once, one undo step
when the wheel rests or the drag ends), and Esc or a click outside leaves
it. A refusal (Display Locked) is said in the status bar in words.

**The drafting backgrounds** (mitcad#5227). The Model tab's background,
a sheet's paper and what a sheet lies on are preferences (Preferences ›
Display, three rows under *Classic drafting selection*): *Model space
background* and *Around the sheet* are *Follow the theme* (the default:
the background above) or *Custom*, *Sheet paper* is *White* (the
default) or *Custom*; each row is a choice with a color button beside it
enabled only for *Custom*, as *View background* and its custom colors
are. Once one is chosen, what is drawn on it follows the color drawn, not
the theme: the ink of entities without a color and of index color 7 is
black on a light background and white on a dark one (lightness below
128), and the marks (the selection and hover highlight and grips, the
snap marker, the constraints' marks, the grid's points, the UCS icon,
the pointer's coordinates) take the light or the dark variant of their
theme roles by it; a sheet's marks follow its paper. The other colors are
drawn as they are. A change paints every open drawing again at once. On
the screen only: plots and exports keep white paper and black ink.

**Named views** (mitcad#5226). The command keeps the established drafting
term and steps: **View**, alias `V`, its options *?*, *Delete*,
*Restore*, *Save* and *Window* as links of the command line, the names a
step asks for offered from the drawing's views; the 3D view's preset views
are never offered there. A view restored shows on its own space (the Model
tab or its sheet, switching to it) and is a view change as Zoom's window
is: no undo step, Zoom Previous goes back. The Model tab opens on the
file's active view, else on the extents. In the sheet panel the views are
listed as the panel's other drafting lists are (the Layers section's
place and look): a section of their own after Layers, its heading
*Named views* in sentence case, a list of up to eight rows before it
scrolls, a row per space (*Model* first, then each sheet with views by its
name, as its tab) with its views under it sorted by name; a click on a
view restores it, a space's row only folds; no section while the drawing
has no views. A layout this rule leaves open (a dialog of the views, their
category and description edited in the panel) is asked from the owner
before it is built.
