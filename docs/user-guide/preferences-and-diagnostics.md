This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Preferences and diagnostics

### Preferences

**Tools › Preferences** holds the settings of MitCad. The page list on
the left shows the pages under five group headings:

- **Look**: Appearance, 3D View, Browser and Timeline, Graphics
- **Work**: General, Design, Sketch, Assembly, Drawings, 3D Print,
  Extrude, Selection card
- **Files**: Files and Saving, Git, Cache, Textures, Fonts, Suppliers
- **Input**: Navigation
- **Connect**: MitCad Cloud, [Sync](#settings-sync), Links, AI Assistants,
  Updates, Diagnostics

A heading only names its group; you cannot choose it. MitCad Cloud, Sync
and Links show only when MitCad Cloud is available. Each page starts with
its name and, beside it, a line that says what it holds. On a longer page, the rows
of one subject are under a section heading, for example **Camera**,
**Orientation cube** and **Light sources** on 3D View. The settings of
one command card have a page named after the card: **Extrude** and
**Selection card**. The Extrude page notes that **Default distance** and **Use drop-down lists
for command options** are on the Design page, and that **Command panel icon
size** is on the Appearance page.

Earlier versions had a long Display page and a General page with many
kinds of settings. Their settings are now on the pages of their
subjects; their names, values and shortcuts did not change. Command
search still finds the pages by the old names: "display" lists the pages
that hold the settings of the Display page.

**Links** has **Open MitCad
Cloud links** (on: an **Open in MitCad** link on MitCad Cloud's pages,
of a project or of a tutorial's lesson, opens in MitCad while MitCad
Cloud is on, see [Tutorials](tutorials.md#tutorials)) and **Ask before opening a
MitCad Cloud link** (on: someone else's design shows its panel first and
a lesson its question, whose **Don't ask again** turns it off; a project
of your own never asks),
see [MitCad Cloud projects](files-and-projects.md#mitcad-cloud-projects). Under them a line says
where the links open: in this MitCad, in another MitCad (another
installation or build), or nowhere. **Make This MitCad Open Links** makes
this MitCad the one your browser hands them to, for your user account and
without administrator rights; the line then says this MitCad. When MitCad
Cloud is on and the links do not reach this MitCad, MitCad asks once when it
starts, "Let MitCad open MitCad Cloud links from web pages?" (or "MitCad
Cloud links open another MitCad. Open them in this one?"): **Register** does
the same as the button, **Not Now** asks again at the next start, and
**Don't ask again** stops the question (**Restore Defaults** for Links
brings it back). If registering fails, the status bar says why.
Command search finds each page by its name or by what it sets, for example "autosave",
"slicer" or "git". The result shows as *Preferences: Cache* and so on.
The window opens no larger than the screen, with its buttons above the
taskbar, and you can resize it. It keeps your size on every page until you
close it, also after **Restore Defaults**, **Export Settings** and **Import
Settings**. In a narrow window, settings that stood side by side go under each
other; in a low one the page scrolls and the buttons at the bottom stay in
sight. Point at a setting to read more about it than its page shows. On Linux
and Windows, a small picture beside **Hidden edge style** and **Body edge
width** shows the line you chose.

The settings of the Navigation page and the settings that were on the
Display page (now on the Look pages, Drawings, Extrude, Selection card
and some on Design and Sketch) apply at once to every
open design, whichever design you opened Preferences from, and they are
kept for the next start. A choice made in one design's View menu (its
visual style, camera, background or grid) changes that design and is
kept for the designs you open next; it no longer undoes what you chose in
Preferences, such as your mouse mapping.

**Search settings.** The field above the page list has the keyboard when
Preferences opens. Type a few words: a setting matches when each word is
in its label, in one of its choices (for example "dark" finds the Theme)
or in its tooltip, in any order. The page list shows how many settings
match on each page, for example *3D View (3)*, and grays the pages without
a match; you can still open them. Section headings do not count as
matches. The matching settings are highlighted,
and a tab with a match is marked. Return goes to the first match, Esc
clears the field, and Down goes to the page list. The words stay while
Preferences is open. Chosen from Command search, *Preferences: Design*
found by "temperature" opens with that word in the field.

**OK, Apply and Cancel (Windows and Linux).** **OK** saves the changes on
all pages and closes Preferences. **Apply** saves them too and leaves
Preferences open on the same page, so that you see the effect and can go on.
**Cancel**, Esc and the window's close button drop the changes you made
after the last **Apply**, or all of them if you did not apply. What you
applied stays.

On macOS, the same pages are in the **Settings** window
(MitCad › Settings, Cmd+,). Changes apply at once and are saved
automatically. There is no OK. After each change the note *Changes are
saved automatically* shows under the page for a few seconds. The
background can follow the system's appearance. When the design is in full
screen, Settings opens above it in the same Space, and you can go on
working in the design behind it. Cmd+W closes Settings and leaves the
design open.

**Settings that take effect at the next start.** The **Language**,
**Interface size**, **Text size**, **Icon size**, **Command panel icon
size**, **Font** and **Layout**
are read only when MitCad starts. Each has a note or a question that
says so. When Preferences closes after you saved a change to one or more of
them with OK or Apply, MitCad asks one time if you want to restart now.
**Apply** alone does not ask, and Cancel after it still does. The question
names all the waiting changes. **Restart Now** closes the window as a quit does and
starts MitCad again. If the design has unsaved changes, MitCad saves it
or asks about it first. Cancel keeps MitCad open. A saved design opens
again after the restart; without one, MitCad starts as usual. **Later**
keeps the changes for the next start. MitCad does not ask when you set
such a setting back to the value it started with, or when you change
only other settings. In the macOS Settings window, which has no OK, a
**Restart Now** button shows at the bottom while such a change waits. It
does not interrupt you while you move a slider, and it goes away when
you set the value back.

**Sort menus alphabetically** (Appearance page, **Menus and toolbars**) is off by default: the
toolbar's menus, the visual styles of **Visual Style** on the navigation
bar, the menus of the ☰ button (File, Edit, View, Tools, Window and Help)
with their submenus, and the context menus of the view, the browser and
the timeline list their commands in the order they are made in (the
toolbar's and the ☰ button's in the order of their layout). Turned on, each menu lists its entries from A to Z by the names
it shows in the interface language, numbers by their value (2 before
10), with the separator lines between commands hidden. A submenu is
sorted by its name among the other entries and its own entries the same way, also the context menu's **More** and
the browser's **Material**.
The menu of the **»** button, which lists the toolbar's groups that do
not fit, opens their menus sorted too. **Repeat** and **Recent Commands**
stay at the top of the context menu above one separator when available.
The ☰ button's menu lists its menus from A to Z too, and **File** and
**?** in the title bar row open the same sorted menus. The designs in
**Open Recent** stay newest first, and the open designs in the Window menu
stay in their order below its commands. On macOS the menu bar at the top
of the screen keeps its order, except in **View › Visual Style**.
The rendering commands sort with the other entries in both **Visual
Style** menus. The commands do the
same as before, with the same shortcuts and checks, and a split button
on the toolbar still runs its own command. Turn sorting off to see the
configured order and separators the next time a menu opens. MitCad
remembers the choice when it restarts.

**Environment** (3D View page; **View background** in the macOS Settings
window) sets the background of the 3D view. Its default on every
platform is **Follow System** (in the list: *Automatic Background (follow
system)*). Follow System follows MitCad's theme, the same as the window
does: a dark blue-gray gradient when the window is dark and a light gray
one when the window is light. This is so with the **Theme** set to
System (your computer in dark or light mode), Dark or Light, and after
**Restore Defaults**. When the theme changes while MitCad runs, the view
changes with it at once. The other backgrounds (Gradient, Light, White,
Dark, Custom) stay as you choose them, whatever the theme.

**Brightness in Dark** (Appearance page, on the **Theme** row) sets how
brightly the 3D view lights shaded bodies while MitCad's theme is dark
(Dark, or System with your computer in dark mode), so that light bodies
do not glare against the dark window. It goes from 40 % to 100 % of the
light theme's lighting; the default is 75 %, and 100 % lights the bodies
as the light theme does. The view takes a new value at once; Cancel puts
the saved one back. With the light theme the view always has the
standard lighting, and switching back to the dark theme brings your
value back. The faces keep their shading against each other, and edges
and the highlights of the selection and the hover keep their colors. The
setting is yours, not the design's: it applies to every design you
open, while the appearances of bodies and faces stay in the design. The
rendered view keeps the exposure of **Render Environment**. **Restore
Defaults** of the Appearance page sets it back to 75 %.

The table that follows lists the pages. Each page has a chapter in this
guide that explains its settings.

| Page | What it sets | Refer to |
|---|---|---|
| **Appearance** | **Theme** (with **Brightness in Dark**), **Interface size**, **Text size**, **Icon size**, **Command panel icon size** (**Same as Icon size** by default), **Font**. **Layout** (see [Layouts](the-window.md#layouts)), **Compact view** and, in the Docked layout, **Panel layouts**. **Sort menus alphabetically** (off by default), **Show quick-access toolbar**, **Toolbar labels**, **Restore Default Layout**, **Show the menu bar**, **Show the Boost development button**, **Show the Discord button** and **Show the menu bar in the window**. **Selection color**, **Selected line width**, **Hover color**, **Selected face color**, **Component colors** (the palette, None to turn the colors off in the Browser and the timeline, and its eight swatches). **High-contrast pointer**, **Show hints in the message band**, **Keep messages in the band** (6 s, 15 s or Until closed), **Warnings at cursor** (with **Show for** and **Position of warning**) | [The window](the-window.md#the-window), [Layouts](the-window.md#layouts), [Quick access](the-window.md#quick-access), [Messages and their history](the-window.md#messages-and-their-history), [Selection](the-window.md#selection), [Components](components-and-assemblies.md#components), [Browser](browser-timeline-and-parameters.md#browser) |
| **3D View** | **Camera**, **Focal length** (perspective and **Anaglyph 3D**), **Anaglyph 3D** (**Stereo depth**, **Convergence**). **Orientation cube** (with its **Style**, **Size**, **Reset Position** and **Label height**) and **Show the orientation cube**. **Environment** (the view's background, with **Custom top** and **Custom bottom**). **Light sources** (see [Light sources](#light-sources)). **Hidden edge style**, **Body edge color**, **Body edge width**, **Ignore body appearances in wireframe styles**, **Default transparency**, **Small circles**. **Origin planes** and **Plane color**. **Show the navigation bar** (on by default) and **Show the version in the view** (on by default). **Screen size** (**Calibrate…**: see [Zoom to scale](the-window.md#zoom-to-scale)) | [View and navigation](the-window.md#view-and-navigation), [The window](the-window.md#the-window), [Browser](browser-timeline-and-parameters.md#browser) |
| **Browser and Timeline** | **Browser row spacing**, **Browser background** (with **Rows at most**), **Browser Activate button** and **Browser Show eye**. **Show used sketches under their features** (off by default), and with it **Show sketch buttons on feature rows** (off by default) with **Open a sketch from its button with**: Double-click (the default) or Single click, and **Show sketch eyes on feature rows** (off by default; [Open a sketch from its feature's row](browser-timeline-and-parameters.md#browser)). **Show design policy in the Browser**. **Ghost inactive components**, **Global opacity** (how opaque they are, 20 % by default) and **Highlight the active component in the Browser** (off by default). **Timeline** ([The History list](browser-timeline-and-parameters.md#the-history-list)), **History list row spacing**, **Sketch steps**, **Drag the Timeline out by its edge** (on by default; [the Timeline in its own window](the-window.md)) | [Browser](browser-timeline-and-parameters.md#browser), [Timeline](browser-timeline-and-parameters.md#timeline), [Components](components-and-assemblies.md#components) |
| **Graphics** | **Anti-aliasing** of the 3D view. **Render device** and **Render worker**: for the Rendered view (**View › Visual Style › Rendered**) and **Render Image** only, not for the shaded 3D view, Section Analysis or sketches. **Use the GPU for large simulations**, **Simulation Glyphs** | [View and navigation](the-window.md#view-and-navigation), [Render device](appearances-and-rendering.md#render-device) |
| **General** | The **Language** of the interface. **Start action**, **Show splash screen at startup** (on by default) and **Quit MitCad when the last design is closed**. **Open in the current window**, **Open designs in** and **Ctrl+Tab switches** | [Language](#language), [The Start tab](the-window.md#the-start-tab), [Several designs at once](files-and-projects.md#several-designs-at-once) |
| **Design** | **Default units for new designs**: mm, cm, m, in or ft (mm by default), and under it **Default sketch length decimal places** for each unit ([Sketch decimals for new designs](browser-timeline-and-parameters.md#sketch-decimals-for-new-designs)). **Temperature unit**. **Default design preset**. **Ground first component** (off by default): grounds a new design's Component1, and the first component you make in a design that has none. The first component you insert into an empty assembly is grounded with this setting on or off (see [Components](components-and-assemblies.md#components)). **Default material** (Steel by default): the material new designs start with, a built-in one or one of My library (see [Materials](appearances-and-rendering.md#materials)). The *Import tolerance* of imported files. **Default distance**: the distance new extrusions, chamfers and offsets start with, in the unit of Default units for new designs; Off (0) by default (see [Default distance](browser-timeline-and-parameters.md#default-distance)). **Hold Ctrl to hide the preview**. **Use drop-down lists for command options** (off by default): command panels show choices as lists of their names instead of buttons with pictures (see [Settings behind a field](browser-timeline-and-parameters.md#settings-behind-a-field)). **Ask to activate the component of a picked face**, **Click adds to the selection in the 3D view** and **Pick the active component first** | [Units](browser-timeline-and-parameters.md#units), [Import](import-and-export.md#import), [Default distance](browser-timeline-and-parameters.md#default-distance), [Components](components-and-assemblies.md#components), [Selection](the-window.md#selection) |
| **Sketch** | **Scale the sketch to its first dimension**: on or off. **Click adds to the selection in sketches**: on or off (off by default). **Keep the selection after a constraint**: on or off (on by default; the same setting as the Sketch Palette's *Keep Selection*; see [Constraints](sketches.md#constraints)). **Esc leaves an unchanged sketch**: on or off (off by default; see Finish Sketch in [Shortcuts](commands-and-shortcuts.md#shortcuts)). **Show profiles when a sketch opens**: on or off (on by default; see [Sketch mode](sketches.md#sketch-mode)). **Profile fill** and **Opacity**: the color (the usual light blue until you choose one) and the opacity, 0 to 60 % (40 % by default; 0 % shows the outlines only), that every sketch's regions are shaded with, the sketch you edit and the finished sketches shown in the design; *Show profiles* turns the shading of the sketch you edit on or off (see [Sketch mode](sketches.md#sketch-mode)). **Project the face's edges into a sketch on a face**: on or off (on by default; see [Sketch mode](sketches.md#sketch-mode)). **Hide planes while sketching**: on or off (on by default; on, a 2D sketch hides the origin planes and construction planes while you edit it, and its axes and points stay; see [Sketch mode](sketches.md#sketch-mode)). **Hide a sketch when a feature uses it**: None, All features (the default) or Non-construction features (None: a sketch stays shown when a feature such as Extrude starts to use it, until you hide it with its eye; Non-construction features: it stays shown while only construction features such as Helix Curve or Plane Along Path use it; see [Browser](browser-timeline-and-parameters.md#browser)). **Hide construction geometry of finished sketches**: on or off (off by default; on, the sketches shown that you do not edit leave their construction curves out of the view, and a command whose input takes sketch curves shows them until it ends; see [Sketch mode](sketches.md#sketch-mode)). **Look at the sketch plane when a sketch opens**: on or off (on by default; off, a 2D sketch you create or edit opens in the view you had, unless its plane is seen almost edge-on; see [Sketch mode](sketches.md#sketch-mode)). **Apply Fit on sketch edit**: on or off (off by default; on, Edit Sketch frames the sketch as Fit does; see [Sketch mode](sketches.md#sketch-mode)). **Apply Fit on sketch creation**: on or off (off by default; on, a new 2D sketch opens framed as Fit frames it; see [Sketch mode](sketches.md#sketch-mode)). **Fit zoom**: 25 to 400 % (100 % by default: the Fit view; for both, enabled while either is on, and its value is kept while both are off). **Circle and arc dimensions**: Auto (the default: a diameter for a circle, a radius for an arc), Radius or Diameter (see [Dimensions](sketches.md#dimensions)). **Pause alignment hints with**: *Alt or Shift* (the default), *Alt*, or *Shift*: the key that pauses Line Extensions and Point Alignment while a drawing tool runs; with one key chosen, the other key's Pointer move gestures move the view while a 2D sketch tool runs (see [Snaps and auto constraints](sketches.md#snaps-and-auto-constraints)). **Dimension text**: Value (the default), Name or Name = value: what a sketch dimension shows; the open sketches follow at once (see [Dimensions](sketches.md#dimensions)). **Remember variants** and **Share variants with toolbar**: on or off (both off by default; see [Sketch mode](sketches.md#sketch-mode)). The gear at the right of the Sketch Palette's title opens this page. **Snap to alignment guides**: on or off (on by default; off, Point Alignment's guides are shown but the cursor does not snap to them and they add no constraint; see [Snaps and auto constraints](sketches.md#snaps-and-auto-constraints)). **Custom style for fully constrained curves**: on or off (off by default: the automatic look). **Constrained curve color** and **Constrained line width** (Thin, Normal or Thick; Normal and a green by default): the look of fully constrained curves while the custom style is on, kept while it is off (see [Sketch mode](sketches.md#sketch-mode)). **Construction curve color**: the color of free construction curves (the orange by default; see [Sketch mode](sketches.md#sketch-mode)). **Projected line width**: Thin (the default, as wide as the other curves), Normal or Thick: how wide projected curves are drawn (see [Sketch mode](sketches.md#sketch-mode)). **Fade bodies**: 10 to 95 % (90 % by default): how see-through Fade Bodies of a sketch's context menu makes the bodies ([Sketch mode](sketches.md#sketch-mode)). **Value field width**: 6 characters up to the width the value fields have by default (the default, as many digits as that width holds with your font): how many characters a drawing tool's value field for a length, an angle or a count makes room for when it shows; fewer keep more of the sketch in view. A longer value or expression still widens the field while you type, and it shrinks back when the text gets shorter. A change applies from the next tool you start; the Text tool's field and the dimension editor keep their widths. **Show viewport size**: on or off (off by default; on, the 2D sketch editor shows the width and height the view spans; see [Sketch mode](sketches.md#sketch-mode)). **Trim trailing zeros from sketch lengths**, **Sketch angle decimal places** (0 to 12, 4 by default) and **Trim trailing zeros from sketch angles**: what new designs start with (off, 4, off by default; see [Sketch decimals for new designs](browser-timeline-and-parameters.md#sketch-decimals-for-new-designs)). **Show sketch points**: on or off (off by default; on, every sketch draws its end, center and sketch points, the edited one, the finished ones shown and 3D sketches, and the Sketch Palette's *Show points* starts checked; see [Sketch mode](sketches.md#sketch-mode)). **Show center points**: on or off (on by default; off, while *Show points* is off a circle's, arc's or ellipse's center point is not drawn either, and you can still point at it, snap to it, drag it and select it; see [Sketch mode](sketches.md#sketch-mode)). **Show Autoselect after sketching**: on or off (on by default; off, the selection card leaves out Autoselect's groups of a finished sketch's areas; see [Selection](the-window.md#selection)). **Add constraints while drawing**: on or off (on by default; off, the drawing tools' snaps and inferences place points without adding constraints, and a snap to the origin gives a free point; see [Snaps and auto constraints](sketches.md#snaps-and-auto-constraints)). **Project body references as construction**: on or off (off by default; on, the curves MitCad projects from a body by itself, for a drawing tool's snap, Point, a paste or drag, Sketch Dimension or a constraint, are construction geometry that bounds no profile; Project keeps its own Geometry Type; the same setting as the Sketch Palette's *Project Body References as Construction*; see [Sketch mode](sketches.md#sketch-mode)). **Dark value fields on a dark view**: on or off (off by default; on, the value fields a sketch shows over the view while you draw or edit a dimension, with their name labels, the fx and step arrows and the R/Ø switch, and the values of the dimensions in the sketch are dark with light text while the view's background is dark (a dark **Environment** on the 3D View page, or Follow System with a dark theme); on a light background they stay light). **Sketch pen pointer** and **Sketch precision cross**: on or off (off by default): a pen as the pointer while you sketch, and a slim cross while a sketch tool is active (see [Sketch mode](sketches.md#sketch-mode)) | [Dimensions](sketches.md#dimensions), [Selection in sketch mode](sketches.md#selection-in-sketch-mode) |
| **Assembly** | **When the picks are in another component than the active one**: Ask (the default), Use the component that holds both, or Keep the active component. **Component activation action**: None (the default), Collapse previous, collapse target, Collapse previous, expand target, Collapse target, or Expand target (see [Browser](browser-timeline-and-parameters.md#browser)). **Start Edit in Place from a linked component's row**: on or off (off by default; on, a linked component's Browser row has an Edit in Place button, and a double-click on the row in an Assembly design starts Edit in Place; see [Components and assemblies](components-and-assemblies.md#components-and-assemblies)). **Warn when no component is grounded**: off by default; on, a design that places components with none of them grounded shows a warning in the message band when it opens (see [Components](components-and-assemblies.md#components)). **Warn after dragging a component** (off by default): a drag in the view that moved components shows how far they moved, with Undo, Reset Pose or Put Back (see [Dragging components](components-and-assemblies.md#dragging-components)). **Name new joints after their type** and under it **Rename a joint when its type changes**; **Name new motion links after their type** and under it **Rename a motion link when its type changes**: off by default; on, a new joint is named Revolute1 rather than Joint1 and a new motion link Gears1 rather than MotionLink1, and with the second on too a changed Type renames it while its name is automatic; the second is available only while the first is checked (see [Joints and constraints](components-and-assemblies.md#joints-and-constraints), [Motion links](components-and-assemblies.md#motion-links)) | [Joints and constraints](components-and-assemblies.md#joints-and-constraints), [Browser](browser-timeline-and-parameters.md#browser) |
| **Drawings** | **Classic drafting selection** (off by default). **Preview drawing views while placing** (on by default; off, a new drawing view, Plot to Sheet and Model Space View show only a quick box or frame while you place them). **Always show corners in drawings** and **Corner dot size**. **Model space background**, **Sheet paper** and **Around the sheet** | [2D drafting: the Model tab](outputs.md#2d-drafting-the-model-tab), [2D drafting: selecting and grips](outputs.md#2d-drafting-selecting-and-grips) |
| **3D Print** | The slicer | [3D printing](outputs.md#3d-printing) |
| **Extrude** | **Extrude starts with**: Operation from the bodies it touches (the default) or New Body. A note on the page says that **Default distance**, which Extrude, Chamfer and Offset start with, and **Use drop-down lists for command options** are on the Design page | [Extrude](create-features.md#extrude), [Default distance](browser-timeline-and-parameters.md#default-distance) |
| **Selection card** | **Selection card** › **Lines**: the lines the card shows: Component, Body, Area, Volume, Mass, Material and Totals | [Inspect](modify-features.md#inspect-measure-annotations-and-section-analysis) |
| **Files and Saving** | Autosave: **Save recovery data every** 1 to 60 minutes (on or off), the **Recovery folder** with Open Folder. **Lock designs outside projects while editing** (on by default; see [Edit locks](files-and-projects.md#edit-locks)). **Save of a new design**: Ask (the default), On this computer or To a project. **Name of a new design**: a pattern with the date and time, such as `{YY}{MM}{DD}_{HH}{mm}` (empty by default: Untitled, or Design1 in a project), and **Save new designs at once in**: a folder where a new design gets its file at once (off by default); see [Saving and recovery](files-and-projects.md#saving-and-recovery). **Follow the initial folder** (off by default): Save As and Export start in the folder where the design was first saved (see [Open and Save As](files-and-projects.md#open-and-save-as)). **Quick Snapshot format**: PNG (the default) or JPEG. **Idle after**: 1 to 120 minutes (10 by default) without a key, click or command, after which a design's Active time in Design Properties stops until you work again (see [Components](components-and-assemblies.md#components)); the edit lock of a project has an idle time of its own | [Saving and recovery](files-and-projects.md#saving-and-recovery), [Edit locks](files-and-projects.md#edit-locks), [Inspect](modify-features.md#inspect-measure-annotations-and-section-analysis) |
| **Git** | The git program, the default author, the defaults of projects, live updates, the broker, **Known brokers** | [Sharing a project](files-and-projects.md#sharing-a-project), [Live updates](files-and-projects.md#live-updates) |
| **Cache** | The cache of computed results: on or off, the size, the folder, **Clear**, the memory limit | [Cache of computed results](#cache-of-computed-results) |
| **Textures** | The *Local Folders* of the texture sources. *Allow texture sources on the internet* | [Textures](appearances-and-rendering.md#textures) |
| **Fonts** | The folders of font files that the font chooser of Edit Text and V-Carve lists | [Text, fonts and QR codes](sketches.md#text-fonts-and-qr-codes) |
| **Suppliers** | Your region, and the shops the supplier filters start with | [Your region and shops](libraries.md#your-region-and-shops) |
| **Navigation** | The mouse scheme for orbit, pan and zoom | [View and navigation](the-window.md#view-and-navigation) |
| **MitCad Cloud** | MitCad Cloud on or off, your account and the terms (only when MitCad Cloud is available) | [MitCad Cloud projects](files-and-projects.md#mitcad-cloud-projects) |
| **Sync** | This computer's settings synced through a profile in MitCad Cloud (only when MitCad Cloud is available) | [Settings sync](#settings-sync) |
| **Links** | **Open MitCad Cloud links**, **Ask before opening a MitCad Cloud link**, **Make This MitCad Open Links** (only when MitCad Cloud is available) | [Preferences](#preferences), [MitCad Cloud projects](files-and-projects.md#mitcad-cloud-projects) |
| **AI Assistants** | Connect AI Assistant…, and the folders that an AI assistant connected through MCP can save to and open from | [mcp.md](../mcp.md) |
| **Updates** | The automatic check for updates: on or off. Pre-releases: offered or not. **Check for Updates…**: a check now, its result on the page | [Updates](#updates) |
| **Diagnostics** | **Write a debug log**. **Show frame rate**: the 3D view's frame rate in its corner (off by default) | [Debug log](#debug-log), [Frame rate of the 3D view](#frame-rate-of-the-3d-view) |

**Taking your settings to another computer.** **Export Settings…**, beside
Restore Defaults, saves your settings to a `.mitcad-settings` file. Choose
the groups to save: Preferences, Navigation and 3D mouse, Keyboard
shortcuts, the pins of the navigation bar, the toolbar and the quick-access
group, the toolbar's and panels' layout, the library sources, and My
Library's symbols and thread sizes. Recent
files and the folders and programs of this computer are left out unless
you check them. The file is plain text and the same on every platform.
The Preferences group also carries what MitCad remembers outside
Preferences, for example your own hole presets, the boxes of the Sketch
Palette and the last choices of Create Drawing and of the import dialogs.
On the other computer, **Import Settings…** reads the file and shows what
it holds: who wrote it and when, and its groups. The groups you check
replace that computer's settings of the same groups; the others stay. A
folder or program of the file that the computer does not have is listed,
skipped and not written. The settings apply at once; the language, the
sizes, the font and the layout take effect when MitCad starts again. The
boxes of the Sketch Palette and the choices of the Timeline and the Start
page show in the next window you open. A file from an earlier MitCad does
not have all of these settings: those it does not have stay as they are on
that computer. A file from a newer MitCad is refused: update MitCad
first. My Library is not replaced: the file's symbols and thread sizes are
added to that computer's, in place of the same ones there, and its others
stay.

The toolbar's and panels' layout group carries the left column's split,
the widths of the Command, Browser, inspector, Projects and drawings
panels, whether the Configuration, Browser and History list cards are
folded to their titles, whether the Projects panel
shows (in both layouts on Windows and Linux), whether the toolbar panel is
hidden, and the Docked layout's panels: the side of the window each panel
is docked at, its order there,
and whether it shows. Export Settings takes the panels as the window
shows them; in the Floating layout it takes them as they were when you
last quit MitCad in the Docked layout. The file holds no screen or
monitor details, so the other computer can have other monitors. A panel
that floated is docked on the other computer, at the side it docks back
to. On the other computer, the Docked layout takes the imported panels
when MitCad starts again. A panel that the other computer does not have
is passed over, and the panels the file does not name stay where they
are. A file from an earlier MitCad, without the Docked panels or the
Projects choice, leaves those of the other computer as they are.


**Layout.** The **Layout** setting of the Appearance page selects how the
window is arranged. **Docked** puts the panels in docks around the 3D
view. **Floating** puts the panels as cards over a full-window 3D view.
Floating is the default. On Windows and Linux nothing stays above the
view: the title row is a flat bar over the view's top with the menus,
and the toolbar floats under it as one panel with the workspace selector
at its left. Refer to [Layouts](the-window.md#layouts).

The layout takes effect when MitCad starts. After a change, MitCad asks
if it must restart now, one time for all the settings that wait for the
next start (refer to [Preferences](#preferences)). **Restart Now** closes the window as a quit
does. Then it starts MitCad again with the design open. Before the
window closes, MitCad saves a design with unsaved changes, or asks
about it. Cancel keeps MitCad open. **Later** keeps the selection for
the next start. `--chrome=docked|floating` on the command line replaces
the setting for one run.

**Components in Preferences.** The Browser and Timeline page has **Ghost
inactive components** and **Highlight the active component in the
Browser** (off by default), and the Design page has **Pick the active
component first**. Each of them can be set to off. Refer to [Components](components-and-assemblies.md#components) and
[Browser](browser-timeline-and-parameters.md#browser).

**Navigation bar on the 3D View page.** **Show the navigation bar** is on
by default. Clear it to hide the bar at the bottom of the view. Refer to
[View and navigation](the-window.md#view-and-navigation).

**Orientation cube on the 3D View page.** **Show the orientation cube**
is on by default. Clear it to hide the cube with its house, arrows,
**Pan** and **Zoom** buttons and handle in every window; Home, the keys 1
to 7, View › Standard Views and a 3D mouse still turn the view. Refer to
[View and navigation](the-window.md#view-and-navigation).

**Git.** The Git page of Tools › Preferences sets:

- The git program that sends and gets the versions of Git projects.
  MitCad finds it on `PATH`, on Windows also where Git for Windows
  installs itself. You can also select it. Git does its own sign-in.
  Local projects do not need git. The line under the field shows the
  version found, or why git was not found. A long message wraps, and
  its tooltip shows all of it.
- The default author, used when git has none
- The defaults of projects: send each version at once, and how often to
  check for newer versions
- If live updates are permitted. When they are off, no project connects
  to a broker.
- The broker that New Project offers
- **Known brokers**: the brokers you answered the trust question for,
  with the user you signed in as. **Sign Out** removes a broker's user
  name and password from the keychain. **Forget** also removes the
  answer, so that the next connection asks again.

Refer to [Sharing a project](files-and-projects.md#sharing-a-project) and
[Live updates](files-and-projects.md#live-updates).

**Textures.** The *Local Folders* of the texture sources are the
**Texture folders** that you add on the Textures page with **Add…**
(**Remove** takes the selected ones off the list). MitCad also searches
the subfolders for PNG and JPEG images named by their maps, such as
`oak_diff.png` and `oak_nor_gl.png`, and embeds a texture that a design
uses in the design. MitCad uses the
internet only when you permit it. The first time you select an online
source, MitCad asks. If you answer No, MitCad asks for nothing from the
internet. *Allow texture sources on the internet* on the Textures page
changes the answer later. Refer to [Textures](appearances-and-rendering.md#textures).

**Fonts.** The font chooser of Edit Text, V-Carve and Trace lists the bundled Droid Sans
and Relief SingleLine CAD (single lines, for engraving) and the installed fonts. Then it lists the font files of the **Font
folders** of **Preferences › Fonts** and their subfolders (**Add…**
chooses a folder, **Remove** takes the selected ones off the list). Each
font has a preview in the theme's text color. **File…** beside the chooser selects any font file
(`.ttf`, `.otf`, `.ttc`, `.woff`, `.woff2`). A text keeps its font
file's outlines in the design, so the design looks the same on a
computer without the file. Refer to [Text, fonts and QR codes](sketches.md#text-fonts-and-qr-codes).

**3D Print.** The 3D Print page sets the slicer. MitCad finds it
automatically where possible. You can also select another program, for
example an AppImage or, on macOS, an application in the Applications
folder. Refer to [3D printing](outputs.md#3d-printing).

**AI Assistants.** The AI Assistants page has **Connect AI Assistant…**
and lists the **Folders for designs**: a connected AI assistant may save
the open design to these folders and open designs from them. There are
none until you add one: **Add…** chooses a folder, **Remove** takes the
selected ones off the list (the files stay). Connect in Connect AI
Assistant adds its folder too. Refer to [mcp.md](../mcp.md).

### Settings sync

**Preferences › Sync** keeps the settings of your computers the same
through a profile in MitCad Cloud. It needs a MitCad Cloud account.

Sync is off until you turn it on, on each computer. Signing in does not
turn it on: until then MitCad sends none of your settings and changes none
of them.

To turn it on, check **Sync this computer's settings** and choose one:

- **Upload this computer's settings as a new profile**: give the profile a
  name, for example *Desktop*.
- **Use an existing profile on this computer**: MitCad first shows each
  setting that would change, with its value now and in the profile. **Keep
  This Computer's Settings** changes nothing.

Then click **Turn on Sync…**. Checking the box alone does not turn sync on.
If you click **OK** or **Apply** before **Turn on Sync…**, MitCad asks
whether to turn sync on or leave it off.

From then on, a setting that you change here shows on your other computers
that follow the same profile, usually within seconds. A computer that
follows another profile keeps its own settings. If you change the same
setting on two computers at the same time, the change saved last stays.
While Preferences is open, changes from other computers wait until you
close it. A setting that you change there keeps your value, and the others
take the profile's. A few settings, such as the language, take effect when MitCad
starts again, and the status bar says so.

On the page you can also:

- rename **This computer**
- choose another profile under **Follows the profile**; MitCad shows what
  changes first
- make, rename, duplicate and delete profiles (**New Profile…**, **Manage
  Profiles**), or open them in your browser with **Manage on the Web**
- choose what the profile holds, for example **Units and defaults** or
  **Keyboard shortcuts**. **Panel layout, without window positions** is off
  at first
- keep the keyboard shortcuts that you change here for this operating
  system only
- see when the settings were last synced, and sync them with **Sync Now**

If you make this computer follow another profile on the web, its settings
change here at once. **Undo** on the page goes back.

**What never leaves the computer:** window sizes and places, recent files,
folders and programs, the render device, caches, usage counts, and every
key, password and AI service address. A component library in a folder of
your computer, or one whose address holds a password or token, stays too.

**Organization profiles.** An organization can share a profile. Follow it
directly, copy it to your own profiles (**Manage Profiles**, then for
example **Copy Workshop to My Profiles…**), or choose it under **Based on**: its settings then apply
where your profile has none. The organization can lock settings. A locked
setting is grayed on its page in Preferences, which says who set it, and
it goes back if you change it another way.

Clear **Sync this computer's settings** to turn sync off here. Your
settings stay as they are, and the profile stays in MitCad Cloud. When you
sign out, sync pauses. It goes on when you sign in again with the same
account.

### Light sources

The modeling view lights shaded bodies with three lights that turn with
the view, so that the same side of a part is always lit the same way as
you orbit, and with an ambient light that reaches every face:

- **Main light**: the strongest, from the upper left (Horizontal angle
  -45°, Vertical angle 30°, 65 %). It shapes the faces.
- **Backlight**: from behind the model and above (165°, 40°, 30 %). It
  brings out the outline and faces turned away from you.
- **Fill light**: weaker, from the right and a little below (60°, -10°,
  25 %). It lifts the shadows of the main light.
- **Ambient light**: 30 %, so that no face is black.

Together they light every face between 30 % and 95 % of its color, and
the faces of a box stay apart from an isometric view and as you orbit.
The shine of a body's surface is a soft, neutral one: a flat face turned
almost toward you, a little left and above, gets brighter for a few
degrees of a turn but keeps its color, so its edges and small steps on it
stay visible, in the light and the dark theme. This shine is the modeling
view's only: the appearances saved in the design and the rendered view
keep their own. To change the lights,
open the **Light sources** section of the 3D View page of
Preferences (or search for *light*). Each of the three lights has a check
box that turns it on or off, a **Horizontal Angle** (0° is from where you
look, positive from the right, 180° from behind the model), a **Vertical
Angle** (0° level with your eye, positive from above), a **Color** and an
**Intensity**; the Ambient light has a color and an intensity. The
**Preview** under them shows a sphere and a box lit as you set the lights,
and the view takes each change at once. In the Preferences dialog OK and
Apply keep the change, and Cancel puts the lights back as they were last
saved; the Settings window
keeps each change as you make it. **Restore Defaults** of the 3D View page
brings back the lights above.

Two check boxes under the lights help to read a model without the rendered
view. Both are off at first, and each works without the other:

- **Ground shadows**: a soft shadow on the ground under the lowest body shown.
  It follows the bodies as you move, show or hide them. You do not see it
  from below, and you cannot pick it.
- **Ambient occlusion**: recesses, inner corners and places where faces lie
  close together get darker. Edges, sketches and the selection keep their
  colors. See-through bodies are left as they are. While a large model turns
  slowly, and in Anaglyph 3D, the view is drawn without it.

They show in the shaded styles, not in the wireframe ones.

The lights are yours, not the design's: they apply to every design and
every window, and **Export Settings** and **Import Settings** take them
along. **Brightness in Dark** dims all of them alike in the dark theme.
They do not change the colors of edges, of the selection and of the
hover, the orientation cube (it keeps the default lights, so it stays as
clear against the background whatever you set; **Brightness in Dark**
dims it with the rest), the appearances saved in the design, the rendered view and Render
Image (lit by **Render Environment**), drawings or printing.

### Language

The **Language** setting of the General page (**Language** section) selects the language of
MitCad's menus, toolbar, panels and dialogs: **Automatic**, **English**,
or a language MitCad has, listed by its own name. **Deutsch** is German,
**Français** is French, **Italiano** is Italian, **Polski** is Polish,
**Magyar** is Hungarian,
**Čeština** is Czech,
**한국어** is Korean,
**Português (Portugal)** is European Portuguese,
**Български** is Bulgarian,
**Română** is Romanian,
**Hrvatski** is Croatian,
**Ελληνικά** is Greek,
**Nederlands** is Dutch,
**Gaeilge** is Irish,
**Latviešu** is Latvian,
**Malti** is Maltese,
**Lietuvių** is Lithuanian,
**Svenska** is Swedish,
**Slovenčina** is Slovak,
**Slovenščina** is Slovenian,
**Dansk** is Danish,
**Eesti** is Estonian,
**Türkçe** is Turkish,
**Tiếng Việt** is Vietnamese,
**Suomi** is Finnish, **Español** is Spanish,
**Português (Brasil)** is Brazilian Portuguese, **日本語** is Japanese,
**Українська** is Ukrainian and
**简体中文** is Simplified Chinese. Automatic uses the system's first language if MitCad has it and
otherwise uses English. Automatic selects the European and Brazilian
Portuguese catalogs from their respective system locales.
For Chinese, an explicit script takes precedence over the region. For
example, `zh-Hans` selects Simplified Chinese and `zh-Hant` falls back to
English. The selection takes effect after a restart. Missing translations
appear in English. Chinese, Japanese and Korean use system fonts. On Linux,
install `fonts-noto-cjk` if the characters appear as boxes.

Command search also finds a command by its English name. For example,
"preferences" finds Preferences in every language. Names that you give,
parameter names, formulas and file formats stay as they are. The messages
of the model, for example the errors of a feature, show in the language
too; the command line and the assistants read them in English.

Use `--language en`, `--language bg`, `--language cs`, `--language da`, `--language de`,
`--language el`, `--language es`, `--language et`, `--language fi`, `--language fr`,
`--language ga`, `--language hr`, `--language hu`, `--language it`, `--language ja`,
`--language ko`, `--language lt`, `--language lv`, `--language mt`, `--language nl`,
`--language pl`, `--language pt_BR`, `--language sk`, `--language sl`, `--language sv`, `--language tr`
or `--language vi` to select a language for one run.

### Cache of computed results

MitCad keeps the results of costly features on disk in your user cache
folder. Thus, when you open a design again, MitCad computes only what
changed. The same applies to a copy of the design and to an older
version of it. A new version of MitCad does not reuse the results of an
older one.

The Cache page of Tools › Preferences sets:

- The cache: on or off
- The size: 5 GB by default. When the cache is full, the least recently
  used results go first.
- The folder, with Open Folder
- **Clear**
- "In memory, at most": the memory that computed results can take. By
  default, it is a quarter of the machine's memory. While you edit a
  sketch, the results of the features after it stay in memory, also
  beyond this limit. When you leave a sketch without changing it, with
  Finish Sketch or Cancel Sketch, no feature is computed again.

**Help › Diagnostics** shows what the disk cache and the memory cache
hold. The Cache page also opens it. It shows:

- The size against the limit
- Hits and misses
- Disk reads and writes
- Space by feature, by feature type and by design
- Where each result of the last recompute came from
- The OpenGL renderer that the 3D view draws with, as the Docked status
  bar shows it

It has **Clear Memory**, **Clear Disk** and **Export Report**. The
report is JSON, or text when you give it a `.txt` name.

**Manage › Design › Recompute All** computes every feature of the design
again from the start, without the results that the caches keep. Use it
when you think that a kept result is out of date. A progress window
shows when it takes long, and Cancel leaves the design as it was. When a
feature fails, the status line says why. When the new results change a
measured value, such as a driven dimension, Recompute All is one undo
step. When it succeeds, it says how many features it computed and how
long it took: in the message band (Floating) or the status bar
(Docked), and in the message history. A warning or an error that shows,
or a message that waits for you to press its button, stays; the summary
then goes to the history only.

### Updates

Once a day at start-up, MitCad asks its release page if a newer version
is out. **Help › Check for Updates** asks at once. MitCad sends only its
version, the platform and the channel.

When a newer version is out, a bar shows under the toolbar. It has
**Release Notes**, **Install**, **Skip This Version** and **Later**.
Install downloads the update and verifies its signature. Then it closes
MitCad, installs the update and starts MitCad again. Before MitCad
closes, it asks to save changes in every open design.

**Release Notes** shows what changed since your version. When the
update is the next release, it opens that release's page in your
browser. When you are several releases behind, it opens a window,
**Release Notes Since** your version, with the notes of every release
since then, newest first: each under its version, with its date and a
link to its release page. Links open in your browser. The window shows
up to 100 releases and links to the page of all releases for older
ones. If MitCad cannot read the list of releases (offline, for
example), the release page opens instead. The button on the Updates page
of **Tools › Preferences** does the same.

The update belongs to MitCad, not to one design. Every design's window
shows the same bar: a design you open later shows the download's
progress at once, and Skip This Version, Later or Cancel in any window
acts for all of them. Closing a design, also the one where you chose
Install, keeps the download going while another design stays open. If
you quit MitCad or close its last window while the update downloads,
MitCad says that it is still downloading: **Keep Downloading** keeps
MitCad open, and the update installs once it is downloaded; **Stop and
Close** stops the download and closes MitCad. An update that is already
downloaded and verified installs once MitCad has quit.

Install works for the Windows installation and for a Linux AppImage in
a folder of your own. Windows can ask to permit the installer. The
portable `.zip`, other Linux installations and builds of your own get
the release page instead. If a download's signature does not match,
MitCad deletes the download. MitCad never runs it. On Windows, the
download goes to a private folder, and the updater checks the installer
again right before it runs it.

On Windows the update replaces no file while a program from the
installation runs, for example another MitCad window or the MCP bridge
of an AI assistant session (`mitcad-cli.exe`). The updater then names
these programs and asks: **End Them and Install** or **Cancel**. End
Them and Install first asks MitCad to close as when you quit it, so it
asks to save your changes. If MitCad still runs after half a minute,
the updater asks again: **End Anyway** ends it and loses the changes it
has not saved, **Wait** waits again, **Cancel** stops. Then the updater
ends the other programs and installs. Cancel installs nothing. MitCad
then starts again and says the update was not installed; close the
programs it names and choose **Try Again**. The installer with its
pages asks the same with **End Them**, **Retry** and **Cancel**.

The update information of a release has a last day. When it has
expired, the check at start-up offers nothing. **Help › Check for
Updates** still shows the release, without **Install**, and says on
which day its update information expired. If that day has not passed
yet, the date of your computer is wrong: correct it, or get the release
from its release page.

A release can come out for one platform a few days before another.
Until it has a download for yours, the check at start-up says nothing
of it. **Help › Check for Updates** says that the release is out but
has no download for your platform yet, with **Release Notes** and
**Later** only. The notice comes at start-up once the download is out.

MitCad offers the newest release that has a download for your computer,
also when a newer release is already out without one. The macOS
download of a release can come out after the next release, for example:
MitCad then offers that release, with its own release notes, and the
newer one once its download for your computer is out. A Mac with Apple
Silicon and an Intel Mac each get their own download. **Skip This
Version** skips the version offered. On the pre-release channel, the
same holds for pre-releases.

The Updates page of Tools › Preferences sets the automatic check on or
off, and if pre-releases are offered. With the setting off, MitCad
makes no request at start-up. *Check for Updates* still asks when you
select it.

The same page has a **Check for Updates…** button. It asks at once, as
**Help › Check for Updates…** does, also with the automatic check off,
and on the channel the page shows: a channel you have just changed is
used for that check even before you select OK or Apply, and Cancel still leaves
your saved settings as they were. Preferences stays open, and the page
shows the check's progress and its result: up to date, a newer release
with **Install** where this installation can install it, or why the
check failed. A check or a download that is already running is shown
instead of a new check. An update you install from the page waits for
Preferences to close before MitCad closes to install it.

An administrator sets update checks to off for every user, for offline
or managed installations. Then MitCad makes no request at all, and
*Check for Updates* makes none, neither does the button. Preferences
shows the switch off and why. The switches are:

- The environment variable `MITCAD_NO_UPDATE_CHECK=1` on every platform,
  for example in `/etc/environment` or in the system's environment
  variables. Any value but empty or `0` sets the checks to off.
- On Windows, the registry value `DisableUpdateCheck` (DWORD, not 0)
  under `HKEY_LOCAL_MACHINE\SOFTWARE\Policies\Mitcad\Mitcad`:

  ```bat
  reg add HKLM\SOFTWARE\Policies\Mitcad\Mitcad /v DisableUpdateCheck /t REG_DWORD /d 1 /f
  ```

**What is sent.** A check is one HTTPS request for the manifest. On the
pre-release channel, it is two requests, GitHub's list of releases
first. When the newest release has no download for your computer, the
check also reads the list and the update information of earlier
releases, at most 10. An installation adds the download. The requests carry the
User-Agent `MitCad/<version> (<platform>; <channel>)`, for example
`MitCad/0.2.0 (windows-x64; stable)`. They carry nothing that
identifies the user or the machine:

- No cookies. MitCad keeps none and sends none.
- No cache
- `Accept-Language: *` instead of the user's languages
- No telemetry

MitCad uses HTTPS only. It obeys a redirect only from HTTPS to HTTPS,
at most five. GitHub's downloads redirect to its CDN. More:
[updates.md](../updates.md).

### Trial versions

A trial version is a MitCad with work that is not released yet, for the
people who agreed to try it. You get it as a member of a trial channel in
MitCad Cloud. It installs beside your released MitCad, and you can use
both. Its windows are titled **MitCad Trial** with the channel's name, for
example `MitCad Trial — simulation`, and **Help › About MitCad** shows the
channel and the version.

- **Preferences.** The trial starts with a copy of your preferences. What
  you change later in one of the two does not change the other. You sign
  in to MitCad Cloud in the trial separately.
- **Files and links.** Your `.mitcad` files and MitCad Cloud links go on
  opening in the released MitCad. Open a design in the trial with
  **File › Open**.
- **Designs.** The first time the trial saves over a design it did not
  make, it keeps the design as it was beside it, for example
  `bracket (before trial).mitcad`, and says so. A released MitCad may not be
  able to open a design saved by a trial that uses new features; it then
  says that the design is from a trial. Go back to the copy in that case.
- **Feedback.** Reports you send from the trial say which trial they are
  from.

**Updates.** The trial gets its newer versions from its channel. It asks
once a day, or when you click **Help › Check for Updates…**, and installs
nothing without asking. For this you have to be signed in to MitCad Cloud
with your account, and the account has to be a member of the channel. The
notice says when something is in the way: you are not signed in, you are
no longer a member, the channel is closed, or the trial terms wait for
you to accept them. It also says when the version you run has been
withdrawn, with the reason. That version goes on working, but do not rely
on it for designs you need.

When a release newer than your trial comes out, the notice says so and
opens the release's page. The release is installed beside the trial.

Some versions of a channel are **untested**: they were made without
running MitCad's tests. MitCad asks once whether you want those. Your
trial versions in MitCad Cloud turn them off again.

**What is sent.** Unlike the released MitCad's check, a trial's check is
made with your account: MitCad Cloud sees who asks, for which channel, on
which system and with which version.

**Linux.** A trial needs a system about as new as the one it was made on.
If it does not start on an older one, use the released MitCad there.

**Windows.** Install the trial just for yourself. A trial that was
installed for all users does not update itself.

To remove a trial, uninstall **MitCad Trial** with the channel's name
(Windows) or delete its AppImage (Linux). Your designs and the released MitCad stay.

### Feedback and error reports

**Help › Send Feedback** reports a problem or suggests an improvement.
You do not leave MitCad. The report has:

- The kind, one of four tiles at the top. The first three start the
  issue's title (`Bug:`, `Tweak:` or `Feature:`):
  - **Bug**: something is broken.
  - **Tweak**: changes how an existing tool works.
  - **Feature**: makes a wholly new tool in MitCad.
  - **Question**: ask how something works; the answer comes as a reply.

  Click one, press its Alt key (Alt+B, Alt+T, Alt+U, Alt+Q), or move
  between them with the arrow keys.
- A summary
- A description. Its label follows the kind: **What happened** for a
  bug, **What should work differently** for a tweak, **What would help**
  for a feature, **What you want to know** for a question.
- A contact address, if you want one. The issue tracker is public.
- Under **Attach**, four toggles; a toggle that is on has a blue outline
  and a check mark:
  - **Diagnostics**: MitCad's version, the system, Qt and Open CASCADE,
    the graphics renderer and driver, and the window's layout, size and
    device pixel ratio (the ratio the window draws at when the report is
    made, fractional as the system's scaling sets it: 1.35 at 135 %). On
    by default.
  - **Screenshot**: a screenshot of the window. To crop it, drag over the
    part to keep. **Whole Window** undoes the crop.

    The window's screenshot does not show menus, dialogs or other
    windows. To show them, take a screenshot with your system's tool,
    for example the Snipping Tool on Windows, so that it is on the
    clipboard. Then click **Paste Image** under Attach, or press Ctrl+V
    (Cmd+V on macOS) while the keyboard is not in a text field. The
    picture replaces the screenshot and **Screenshot** turns on. You
    can crop it the same way; **Whole Picture** undoes the crop. In the
    summary, the description and the contact field, Ctrl+V still pastes
    text. Paste Image is unavailable while the clipboard holds no
    picture. The pasted picture goes with the report as the screenshot,
    to MitCad Cloud or for the issue form. If it is larger than a report
    takes, the preview says so: crop it, or leave it out.
  - **The design** (off by default; offered while a design is open).
    MitCad then makes a zip for the report, so that the developers can
    open your design as you see it.
  - **Logs**: the logs of this session and the last one (off by
    default). See [Troubleshooting](#troubleshooting).
  - **The imported file**: offered while the open design was made by an
    import in this session (a STEP, `.f3d`, `.ipt`, FreeCAD or other
    file opened in MitCad), also after you saved it. It is the file
    the design came from, as it is on your computer, which is what the
    developers need when an import goes wrong. When the import had
    errors (it stopped early, or its Import Report has error rows),
    **The design** and **The imported file** both start on; otherwise
    both start off. You can turn either one off. If the file has been
    moved or deleted since, the toggle is unavailable and its tooltip
    says why; the report still sends. Like the design, it is private:
    to MitCad Cloud it goes as a private file of the report; for the
    issue form it goes into the design's zip, in its
    `mitcad-report/imported/` folder. Without the design, **Send**
    copies it into a folder of `reports` and opens it in your file
    manager. The report's text never names it.
  - **The imported files**: the same for an assembly (`.iam`, `.sldasm`
    or `.asm`), when the report goes to MitCad Cloud. An assembly keeps
    its parts in files of their own, so the report takes the assembly
    with exactly the files its import read, and no others. The tile says
    how many there are and their size together ("667 files, 233 MB"),
    and how many were missing. MitCad packs them into one zip when you
    send the report. In the zip, folders are named only from the
    files' nearest common folder on: the folders above it, and your user
    name in them, stay out. For the public issue list, **The imported
    file** is the assembly's own file alone.

The design and the imported file are checked against the limit of where
the report goes. To MitCad Cloud that is the limit MitCad Cloud gives for
a report (512 MiB, about 537 MB, unless it says otherwise), so a design
or file larger than 25 MB goes with the report. Without an account,
MitCad Cloud can only be asked once Send has registered this computer:
the preview checks against that 512 MiB, and Send against the limit
MitCad Cloud then gives. For the issue form it is the 25 MB an
issue takes: the preview then says to e-mail a larger file to the test
file address and write its name in the issue.

How large an assembly's files are is only known once they are packed, so
the preview says **packed when sent**. While they are packed and sent
you can keep working; the progress has **Cancel**. When they are larger
than a report takes, MitCad says so with both sizes and nothing is sent
yet: **Send Without the Files** sends the report without them, and
**Back to the Report** opens it again as you wrote it.

A strip above the buttons says where the report goes. While MitCad Cloud
is off, it goes to the public issue list in your browser. The strip also
offers **Sign In…** and **Send Without an Account**: either one turns
MitCad Cloud on and accepts its Terms of Service (linked in the strip),
and the report then goes to MitCad Cloud directly, files included. If you
chose Send Without an Account and cancel the form before sending, MitCad
Cloud is off again: nothing was contacted.

On a screen too low for the whole form (with the screenshot shown, for
example), the form stays on the screen and its contents scroll;
**Preview…** and **Cancel** stay at the bottom.

The form does not block the window: you can look something up in the
design, or use the chat, while it is open. Help › Send Feedback again
brings the open form to the front; there is one form at a time.

**Preview…** may take a moment while MitCad asks MitCad Cloud how reports
are shared. The button is dimmed until the preview shows, and its tooltip
says why. When the answer takes more than a moment, *Waiting for MitCad
Cloud…* shows beside the buttons until it comes. **Cancel** closes the form
without waiting for it.

Send Feedback also opens while MitCad is still computing the design (a
preview that takes long, or does not end): the screenshot and the logs
come as usual. The design itself cannot be read then: the report's
preview says so, and you can send the report without it, or preview it
again once the computation has ended (Cancel in the command's panel
stops it).

**Refine with AI.** For a wish, while the chat's AI agent is ready (set
up and signed in, see [Chat with an AI agent](chat-with-an-ai-agent.md#chat-with-an-ai-agent)),
**Refine with AI** is beside the description. It opens the chat with your
summary and description as
typed so far, the screenshot when **Screenshot** is on, the open design's
name (not its content) and the similar reports the form found. The agent
follows a guide of MitCad's own for wishes: a wish says **what** you want,
**why** (the problem or the work it is for) and **how** you would use
it. It asks you only what is missing, one or two short questions at a
time. When MitCad already has a related feature, it names it with where
it is and asks whether you have tried it and whether it is enough; if it
is, you need not send the wish. Then it fills in the summary and the
description:

```text
What: …
Why: …
How it would be used: …
Existing features: <name> (<where>) — tried: yes/no; enough: no, because …
```

Your own earlier text stays below it under *In my own words:*, unless
the agent's text already holds it with your answers. The agent never
sends: the note *Refined with the AI: check it before you send.* under
the description stays until you edit the summary or the description, and
Preview and Send are yours. A report the agent filled says in its
diagnostics *Pre-triaged by an AI agent*; nothing of the chat's
conversation goes with it. The form moves beside the chat when it would
cover it.

**Help › Send Feedback on a Region** (F9) starts with the part of the
screen where the problem is. The screen dims and the pointer becomes a
crosshair. Drag a rectangle over any part of MitCad: the 3D view, a panel,
a card, or a dialog that is open beside the window. The rectangle stays
clear, with its size in pixels beside it. Two ways work:

- Press F9 once, then drag. Releasing the mouse button takes the region.
- Hold F9 while you drag. Releasing the mouse button or F9 takes the
  region.

Esc, or a click without a drag, cancels, and nothing opens. Nothing under
the dimmed screen reacts to the drag. Send Feedback then opens with the
kind **Bug**, the region as its screenshot (ticked; **Whole Region** undoes
a crop of it) and the description ready for typing. F9 does nothing
while a dialog that blocks the window is open or while you drag in the
view. You can give the command another key in Tools › Keyboard
Shortcuts. On macOS,
MitCad needs the Screen Recording permission (System Settings › Privacy
& Security) to take the region from the screen. macOS asks for it the
first time. Without it, MitCad takes the region from its main window
only: the separate panels and dialogs are then missing from the picture.
MitCad does the same where the screen gives a blank picture of the
region (some graphics drivers and desktops give it all black). If the
picture is still empty, the form says that the screenshot came out empty
and does not attach it: **Try Again** lets you drag over the region
again, and the form keeps what you wrote.

**Preview** shows everything that the report contains, section by
section. There you can edit any part, untick what must not be sent,
change the title, or Cancel. MitCad masks folders and file paths, your
user name and the computer's name before you see the preview
(`<path>/<file>.f3d`, `<user>`, `<host>`). In the recent log it also masks
the names of designs, projects, components and files (`<file>`,
`<project>`, `<component>`). The names of program and
source files stay, so that a stack stays readable. Your design and its
files are never attached, unless you include the design: then they go
into the zip below, which you attach yourself.

**Send** opens MitCad's issue form in your web browser, with the title
and the report filled in. Nothing is sent until you submit the form
there. MitCad holds no account or token. If the report is too long for
the form's link, the report is on the clipboard. Paste it over the
shortened text. MitCad saves a screenshot in the `reports` folder of
its data folder, and the message says where. Drag it into the form.

**Include the design.** The zip is in the same `reports` folder, named
after the report's title and the time, for example
`Bug-Fillet-fails-20261113-142501.zip`. It holds:

- The open design as it is now, also with changes you have not saved
- The designs it links and the image files of its textures, at their
  places in the project, and the project's data that opening them needs
- The report, the screenshot and the log of this run

Nothing else of the project goes in: not its other designs, not files
outside it, not your own settings in it. Unzipped, it opens as a project
again. Names in the zip are not masked, except in the log of this run.

**Preview** shows the zip's name and size in the section **Design**.
Untick the section to send the report without it. After **Send**, MitCad
opens the zip's folder in your file manager, and the issue's text names
the zip. Attach the zip to the issue: drag it into the comment box. Or
e-mail it to testfile@mitcad.org and write its name in the issue. An
issue takes files of at most 25 MB. For a larger zip, the preview and
the message say to e-mail it.

**Error reports.** When MitCad crashes, it writes a crash report. The
report holds the version, the platform, the signal or exception, the
stack of the crashed thread and the last commands you used. It never
holds design content. MitCad offers the report the next time it starts.
A crash of the import process or of the render process is offered at
once. An internal error is also offered at once.

An internal error is one of these:

- The geometry kernel crashes inside an operation. The operation fails,
  and the design stays as it was.
- A command gives an unexpected error.

**Review Report** shows the same preview. Add what you did, edit or
leave out parts, then Send or Cancel. The report carries a duplicate
key, for example `mitcad-1a2b3c4d5e6f`, also in the title. The same
error gives the same key. Thus a search for the key finds the earlier
reports of the error.

**Do not offer error reports again** in the offer sets the offers to
off (setting `reports/offerErrors`). Help › Send Feedback stays. MitCad
keeps the newest 20 crash reports in the `crashes` folder of its data
folder.

Administrators and builds of their own point the reports at another
issue tracker with the setting `reports/issueUrl`. Its value is an
issue list's address, `https://host/owner/repository/issues`, or a
template with `{title}` and `{body}`.

#### Feedback through MitCad Cloud

While MitCad Cloud is off (until you turn it on, see
[MitCad Cloud projects](files-and-projects.md#mitcad-cloud-projects)), feedback goes as
described above and nothing goes to MitCad Cloud.

When you are signed in to MitCad Cloud (the account indicator's Sign In…),
Help › Send Feedback and the error reports send the report there
directly, with its files. No browser and no e-mail are needed. Without
an account, everything works as described above, and the form's strip
has **Sign In…** to send files directly, and **Send Without an Account**.
While MitCad Cloud is off, either one turns it on.

Signing in keeps what you wrote. Once you are signed in, from the form's
**Sign In…** or elsewhere while the form is open, the open form goes to
MitCad Cloud as your account. Its kind, summary, description, contact,
Attach choices, screenshot and added files stay as you left them. If you
cancel the sign-in, the form stays as it was, with **Sign In…** again.
Help › Send Feedback brings the same form back. A report from **Send
Feedback on a Region** keeps its region's screenshot. Signing out sends
the open form to the public issue list again; added files then stay in
the form but go only to MitCad Cloud. Only **Cancel**, or closing the
form, discards what you wrote, and nothing is sent before you click Send
in the preview, which names where the report goes.

**Send Without an Account** sends the report to MitCad Cloud from this
computer, without signing in and without an e-mail address. The form
goes to MitCad Cloud as described below; nothing is sent before you click
Send in the preview. At the first send, MitCad says in one sentence what
is sent: it makes a key on this computer, registers its public half with
MitCad Cloud, and the report then goes there under the name "MitCad app
user". The key stays in the system keychain, and later reports go the
same way without asking. MitCad's replies and status changes show in
**Help › My Reports**, and when MitCad starts the status bar says when
there are new ones; they do not come by e-mail. **Open in MitCad Cloud**
in My Reports (and in the message after sending) opens the report in your
browser, signed in. There you can add an e-mail address or link a GitHub
account: notices then come by e-mail too, and you can use the account on
other computers. Reinstalling MitCad on another computer makes a new
identity; an e-mail address keeps one.

The form is titled **Send Feedback to MitCad Cloud**, and its strip says
"To MitCad Cloud as" your account (or "without an account"), with **My
Reports**. In addition:

- **Add Files…** under Attach attaches other files that show the
  problem. Each added file shows as a chip; its × removes it.
- While you type the summary, **similar reports** show under it in a box
  headed **Already reported**, at most three. **Me Too** adds your vote
  and this computer's masked diagnostics to one, privately, and you hear
  when it changes. You can still send your own report. A report that
  waits for votes before MitCad's team looks at it says so: "Needs 7
  more votes before review". When voting needs more karma from your
  earlier reports than you have, Me Too still adds your diagnostics and
  you still hear when it changes, but no vote is added; its tooltip says
  so.
- Only MitCad's team sees the contact, and the design's zip is private.
- A kind that is not open to you yet is shown off, its tooltip saying
  "Not open to you yet: it needs more karma from your earlier reports".
  MitCad Cloud may keep some kinds for reporters whose earlier reports
  helped. If MitCad Cloud refuses a report for its kind, MitCad shows its
  reason ("Could not send the report: a feature request needs more karma
  from your earlier reports than you have now."); such a report is not
  kept to be sent later.

**Preview** shows the same masked report. Every part now has **Who sees
it**:

- **Public**: everyone on MitCad's feedback board.
- **Private**: only you and MitCad's developers. If you are a member of
  an organization in MitCad Cloud, also its admins and support contacts.

The report's text is the report's own visibility: private text makes the
whole report private. The design's zip is always private: it has no
choice. MitCad preselects the rest:

| Part | Preselected |
|---|---|
| The text (title, description, what happened) | Public |
| The diagnostics (masked) | Public |
| The screenshot | Private |
| The logs | Private |
| The design's zip | Private, always |
| The imported file, or an assembly's imported files | Private, always |
| Added files | Private |

An organization's member's reports are private by default. If the
organization keeps reports private, every part is private, and the
preview says so. A private report is invisible to everyone else, even
its title.

**Send** uploads the report and its files, with progress. A broken
connection continues where it stopped. A report's files, which do not
count in your storage, take up to 512 MiB (about 537 MB) unless MitCad
Cloud says otherwise. When it is sent, a message
names the report's issue, with **Open Report** for its page (**Open in
MitCad Cloud**, signed in, when you sent it without an account). A crash or
an internal error of a known kind joins the issue of that error, and the
message says how many reports it has.

When MitCad offers a crash or an internal error that MitCad Cloud knows
already, the offer says so: how many reports it has and whether it is
being fixed or fixed in a version. **Look at Report…** shows its page.
Sending adds your report to it, with your version and platform; the
design and the logs stay private.

If MitCad Cloud cannot be reached, the report waits on this computer:
"Your report waits and is sent when MitCad Cloud is reachable." MitCad
sends it later, by itself or with **Send Now** in My Reports.

Signed in to MitCad Cloud with an account, **Help › My Reports** opens
your reports page on MitCad Cloud in your browser; the **My Reports**
link in Send Feedback opens the list below in MitCad. Without an account,
**Help › My Reports** opens that list.

**My Reports** lists the reports you sent: who sees each, its
status (New, Needs info, Confirmed, Planned, In progress, Fixed in
0.64, Won't do, Duplicate, and Answered for a question that has its
answer) and the replies of MitCad's team. Select a
report to read the replies; new replies and status changes since you last
looked are listed above the reports, and their reports are in bold.
**Open in Browser** shows its page (without an account: **Open in MitCad
Cloud**, signed in). When
MitCad's team replied or asked something, type your answer under the
replies and click **Send Answer**. Your answer is seen as the report is,
and a report that needed information goes back to the team.

**Add Files…** beside Send Answer adds files to a report you have sent,
also before the team has replied: the assembly that shows the problem, a
picture. The files show as in Send Feedback, each with its × to take it
away. **Send Answer** then sends them, with your text or without one.
Added files are always private, whoever sees the report: only you and
MitCad's developers see them, and in an organization its admins and
support contacts. **Cancel** stops the upload. After Cancel or a broken
connection the files and the text stay in the window: Send Answer goes on
from where the upload stopped. Add Files… shows when MitCad Cloud takes
files for sent reports. A report that is a duplicate of another one takes
none.

### Debug log

When something odd occurs in normal use, a debug log shows afterwards
what MitCad did. Examples are a cursor that stays busy, or a command
that does nothing. **Preferences › Diagnostics › Write a debug log**
sets the log on at once, without a restart. It stays on, also at the
next start, until you set it off. Set it off there, or in the project
indicator's menu (**Turn Off Debug Log**). While the log runs, the
project indicator says **Debug log on**.

The project indicator is in the status bar. In the Mac layout, it is
beside the design's name. For one run only, start MitCad with
`--debug-log` or `--debug-log trace.log`, or with the variable
`MITCAD_DEBUG_LOG=1` (or a file's path).

**The log files.** MitCad writes the log to its log folder. **Help ›
Open Log Folder** opens it. The folder is `logs` in MitCad's local data
folder. MitCad writes one file per start, named
`mitcad-YYYYMMDD-HHMMSS-<process>.log`. At 20 MB, a file continues in a
new one. The folder keeps the newest 10 files, at most 200 MB.

Each file begins with:

- MitCad's version and build
- The system
- The graphics card and its OpenGL renderer
- The command line
- The open design's path
- The switches in use

When the log starts with MitCad, MitCad writes the file when the 3D
view knows its graphics card. This takes at most a few seconds. If
something goes wrong first, MitCad writes the file at once. When you
set the log on, the lines that MitCad kept in memory from before come
first (the newest 5000).

Each line has the time in milliseconds, the level (debug, info,
warning, critical), the thread when it is not the main one, and the
text. MitCad writes the log at least once a second and at every
warning. Thus a crash loses at most a second.

**What a log contains.** Commands, sketch operations, computations,
refusals and warnings. With them come file paths, design names and the
names of features, bodies and sketch entities. What you type into
fields and where clicks pick are left out. The variables
`MITCAD_LOG_TYPED_TEXT` and `MITCAD_LOG_PICKS` set them on separately,
for tests.

Logs stay on your computer. A report (Help › Send Feedback, an error
report) offers the latest log and the newest lines kept in memory. Both
are left out unless you tick them. A ticked log file is not sent, but
its place is shown. Drag it into the issue form.

**In a terminal.** When you start MitCad from a terminal on Linux or
macOS, the terminal shows only its warnings and errors. The session log
and the debug log still get every line. To see every line in the
terminal too, start MitCad with the variable `MITCAD_LOG_STDERR=1`. When
you redirect MitCad's output to a file or a pipe, every line goes there.

### Frame rate of the 3D view

**Preferences › Diagnostics › Show frame rate** shows in the upper left
corner of the 3D view how fast it draws. It is off until you turn it on,
and it then stays on for every open design. The line reads, for example,
`58 fps · 17.2 ms · MitCad 6.4 ms`:

- **fps**: the frames that the view drew in a second.
- **The first time**: how long it took from one frame to the next, on
  average.
- **MitCad**: the part of that time in which MitCad itself drew the frame.

The numbers change while you orbit, pan or zoom, and while the model
moves: a dragged joint, a motion study, an exploded view or a
simulation. They then cover about the last second. When the motion ends,
the line shows the averages of the whole motion until the next one. A
still view draws no frames, so it has no frame rate of its own. Before
the first motion, the line shows `– fps`.

**How to read them.** The screen's refresh rate limits the frame rate.
On a 60 Hz screen, 60 fps is as fast as it gets. When the view is slower
than that:

- A long time per frame with a short MitCad time points at the graphics
  driver, or at the system putting the window together. A smaller window,
  or **Anti-aliasing** off in Preferences › Graphics, shows how much the
  size and the smoothing cost.
- A long MitCad time points at the design: many components, or bodies
  with many faces.

The line is in a screenshot of the window, so you can send one with a
report. It is not in rendered images, turntables, exported pictures,
thumbnails or the pictures that an AI assistant takes of the view.

### Troubleshooting

When MitCad stops responding or quits, its logs tell afterwards what it
was doing. You need not turn anything on for them.

**Session logs.** Every time MitCad runs, it writes its log to a file of
its own in the log folder, whether or not the debug log is on. **Help ›
Open Log Folder** opens the folder. It is `logs` in MitCad's local data
folder: on Windows `%LOCALAPPDATA%\Mitcad\Mitcad\logs`, on Linux
`~/.local/share/Mitcad/Mitcad/logs`, on macOS
`~/Library/Application Support/Mitcad/Mitcad/logs`. The files are named
by the session's start, `session-YYYYMMDD-HHMMSS-<process>.log`. Each
line is written to the file at once, so the file holds everything up to
a hang or a crash, also when you end MitCad from the task manager. The
folder keeps the last 10 sessions, at most 50 MB; older ones are deleted.
A session longer than 20 MB continues in `<name>-2.log`. When MitCad
quits normally, the last line is `--- The session ended`.

**When MitCad stops responding.** After 5 seconds without a response,
the log gets the line "UI not responding for 5 s", with the last command
you used. When MitCad responds again, the log says how long it took. So
the log shows a hang even when you ended MitCad during it. On Windows the
first hang of a session also leaves a hang dump, `hang-<time>-<process>.dmp`,
in the log folder, for the developers' debugger (the line "Hang dump
written" names it, "Hang dump: writing" comes before it, and "Hang dump
not finished after 30 s" says that the dump could not be written during
this hang); the newest 5 are kept. MitCad's command-line program
`mitcad-cli.exe` writes the dump: while MitCad runs, Task Manager lists one
that waits for this, suspended, and it ends with MitCad.
`MITCAD_HANG_DUMP=0` turns both off. When the hang happens while Windows'
own file dialog is open, the line also says "in UI step: the system's file
dialog".

**When MitCad ended unexpectedly.** The next start says so: "MitCad
ended unexpectedly the last time it ran". **Open Log Folder** opens the
folder with that session's log. After a crash, MitCad offers its error
report instead (see [Feedback and error reports](#feedback-and-error-reports)),
which has **Open Log Folder** too. On Windows a crash also leaves a
crash dump, `crash-<time>-<process>.dmp`, in the log folder, for the
developers' debugger; the newest 5 are kept. On Linux and macOS the
error report holds the crash's stack, and the system keeps its own crash
reports.

On Windows, what is left depends on how MitCad ended:

| How MitCad ended | What it leaves | What the next start does |
|---|---|---|
| A crash inside MitCad | An error report and a crash dump | Offers the error report |
| Windows or MitCad ended the process at once because its memory was damaged or a check failed | An error report and a crash dump, written with the help of Windows Error Reporting | Offers the error report |
| MitCad stopped responding and you closed it | The log up to the hang, and a hang dump | Shows the notice. The log says that Windows recorded a hang, when it did |
| The task manager or another program ended MitCad | The log up to that moment | Shows the notice. The log says that nothing is known of the end |
| The computer lost power or restarted | The log up to that moment | Shows the notice. The log says when Windows started again |

The second kind needs Windows 10 version 2004 or later, with Windows
Error Reporting on, as it is unless somebody has turned it off. Without
it, that kind leaves the log only. The log of the next start then has a
line that begins "How session-", with what Windows recorded in its own
application log: the exception and the module of a crash, or a hang.

The import process and the render process leave the same reports and
dumps. MitCad offers their error reports at once.

**When a design does not open for lack of memory.** The message says which
of two things happened. "Opening the design ran out of memory" means that
the system is short of it: close the designs and other applications you do
not need, or save your work and restart MitCad. "Opening the design was
stopped because the geometry kernel could not get the memory that one step
of the design asked for" means that the system has enough and the step is
at fault: closing designs does not help, so send the design with **Help ›
Send Feedback**. The designs that are open stay as they were in both cases.

**Send the logs.** In **Help › Send Feedback**, turn on **Logs** under
**Attach** (this session and the last one). The preview shows the files in the
section **Session logs**; untick it to leave them out. With the design
included, they go into the design's zip. Otherwise **Send** copies them
into a folder of `reports` and opens it: drag them into the issue form.
A log holds file paths, design names and the names of features, bodies
and sketch entities, but no passwords or tokens. The logs are not masked.
