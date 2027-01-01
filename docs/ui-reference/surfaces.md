# UI names, states, navigation and movement modes

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### UI surfaces

Both frontends use these names; macOS uses a platform word only where the
platform requires it (a system menu item such as *Show Sidebar*).

| Term | What it is | In the code |
|---|---|---|
| **Browser** | The tree of the design: components, bodies, sketches, construction geometry, drawings. Not "model browser", "feature tree" or "Model". | `BrowserPanel`, `BrowserController` |
| **Timeline** | The strip of the design's features in order. Not "History" or "feature history"; *history* is the version history, an import's design history, the measure history or a chat's. | `TimelineWidget` |
| **Timeline marker** | The rollback position on the timeline; the features after it are **rolled back**. Not "History marker". UI: *Roll Timeline Marker Here*. | `rollback`, `TimelineWidget` |
| **Command panel** | The panel of a running command: its inputs, OK and Cancel. Not "Inspector". | `CommandPanel`, `NativeForms` |
| **Toolbar**, **tab**, **group** | The strip of tabs (the Solid tab) and their groups (the Assemble group) of commands. Not "ribbon" in user-facing text; *Ribbon* stays the class name. | `Ribbon` |
| **Make tabs** (**3D Print tab**, **Laser tab**, **CNC tab**) | The tabs of everything about making a design, one per manufacturing method (mitcad#1049; one Make tab until the owner's split of 18.11.2026): the tabs of the **Make** workspace, in the Floating toolbar panel (mitcad#1990) and in the Docked tab row with its selector (mitcad#2082). Each starts with its method's groups (3D Print: **Slice**, with *Send to Slicer*, the page's most important button, first on the tab (the owner, 18.11.2026), **Printers**, **Prepare**; Laser: **Export**; CNC: **Setup**, **2D Milling**, **3D Milling**, **Turning**, **Toolpath**), then the same **Materials**, **Annotate** and the Solid tab's **Inspect** group (mitcad#1975). A group without commands is not shown. *Send to Slicer* is the command once called *3D Print*; *3D Print* is the tab's name. | `MAKE_PRINT`, `MAKE_LASER`, `MAKE_CNC` in `app/resources/layout/default.json`, `MainWindowMake.cpp` |
| **Surface tab**, **Sheet Parts tab** | The tabs of surface modeling and of sheet parts, after the Solid tab (mitcad#1975; groups of the Solid tab before). The Sheet Parts tab holds one sheet-parts system whose material and process decide the folds, joints and output (mitcad#1939): sheet metal, board (cardboard, corrugated board, folding carton) and laser-cut sheet such as plywood; it was the Sheet Metal tab until mitcad#2602. Not *Sheet Metal tab*, which names one of its materials only, and not *Sheet tab* (a *sheet* is not a body of open faces in user text, see **Body**). Commands keep their names where they mean metal (*Convert to Sheet Metal*, *sheet metal body*). Each starts with Create Sketch and ends with the Solid tab's **Construct** and **Select** groups. The Surface tab's **Curves** group, before Construct (mitcad#3532, GitHub #1166), holds the curves that go with surfaces: Curve on Face and Offset Curve at home there, Isoparametric Curve, Blend Curve and Intersection Curve as second places whose home stays the Solid tab's Create › Curves. | `SURFACE`, `SHEET PARTS` in `app/resources/layout/default.json` |
| **Mesh tab** | The tab of every mesh tool, after the Surface tab (mitcad#5250, GitHub #1711; the Solid tab's **Modify › Mesh** menu, Convert Mesh and Insert Mesh before): **Insert** (Insert Mesh, a second place whose home stays the Solid tab's Insert), **Repair** (Repair Mesh, Decimate Mesh, Smooth Mesh, Remove Region), **Modify** (Combine Meshes, Offset Mesh, Align Mesh, Plane Cut, Segment Mesh) and **Convert** (Convert Mesh, Fit Surface, Mesh Section), every mesh tool a button there, then the Solid tab's **Construct** and **Select** groups. A mesh tool has its home here. The Solid tab keeps its **Modify › Mesh** menu as second places (repeats), the same tools with Convert Mesh first, so that its mesh tools are in one place too. Reconstruct Mesh stays a point cloud tool, started from a point cloud's Browser row. | `MESH` in `app/resources/layout/default.json` |
| **Assembly tab** | The tab of assembly work, after the Sheet Parts tab (mitcad#2690, GitHub #773; the Solid tab's **Assemble** group before): the **Assemble** group (New Component, joints, constraints, motion, Explode), then the Solid tab's **Select** group. The tab is *Assembly*, its group *Assemble*; an assembly command has its home here. Since mitcad#2859 (GitHub #910, the owner 30.11.2026) the Solid tab has the **Assemble** group again by default, as a second place (repeats), for designs that alternate modeling and assembly; the user can hide it there with its **Show … group** tick. The Assembly tab is for the more advanced assembly work done quickly: its Assemble group is laid out wide (most of its commands buttons), then an **Insert** group of the commands that put components in (Insert from Library, Insert Component, Place Component, From an Open Design…, Component from Web…, Components in This Design…; repeats where they have a home elsewhere), then Select. | `ASSEMBLY` in `app/resources/layout/default.json` |
| **Manage tab** | The tab of what belongs to the whole design rather than to its shapes, after the Make tabs (mitcad#1975): **Parameters**, **Configurations**, **Materials**, **Libraries**, **Share**, **Output**, **Rules**, **Design**. A command that edits the design's parameters, configurations, materials, appearances, rules or settings has its home here and may also show where it is used. **Output** repeats the BUILD tab's Output group (mitcad#3336: **Bill of Materials** its button, **Cut List** and **Welds** rows of its menu), whose home stays on BUILD. | `MANAGE` in `app/resources/layout/default.json` |
| **Second place** | A command shown in more than one place on the toolbar (mitcad#1975: Create Sketch on Solid, Surface and Sheet Parts; Material on Solid › Modify and the three Make tabs). One command, one shortcut; its first place that is not marked a repeat is its home (`CommandLayout::home`). No two commands share a label on one tab. | `"repeat"` in the layout file |
| **Layout** | The window's arrangement: the **Floating layout** (the default) or the **Docked layout**. *Chrome* is a developer word. | `chromeStyle()`, `FloatingLayout` |
| **Command Search** | Finds a command by its name or keywords. | `CommandSearch` |
| **Sketch Palette** | The panel of a sketch's settings and solve state while it is open. | `SketchPalette` |
| **Preferences** | The program's settings: *Tools › Preferences…* on Windows and Linux, *MitCad › Settings…* on macOS (the platform's word). Documents write *Tools › Preferences* and note the macOS name once. | `PreferencesDialog`, `ViewController` |
| **3D View** | The view of the design; the shortcut context of keys that work in it. | `OcctViewer`, `ModelShortcutContext` |
| **Navigation bar** | The View menu's Look At, Fit, Visual Style, Layout Grid and Snap to Grid at the bottom of the view, and after a separator the commands pinned to it, by default Edit Parameters and then Turntable (mitcad#1582, mitcad#3249; mitcad#1589: *Pin to Navigation Bar*, *Unpin from Navigation Bar*): a card in the Floating layout, in the status bar in the Docked layout (mitcad#1086). Not "view toolbar". The default pins rule follows the table. | `NavigationBar`, `NavigationBarPins` |
| **Message band**, **message history**, **warning history** | Where the window's messages show and are kept (see [The message band](band.md#the-message-band)); not the navigation bar. The warning history is the message history's warnings and refused actions alone, opened by *Show Warning History* while Warnings at cursor is on (mitcad#4510); the note beside the pointer is the *notice at the pointer*. | `MessageBand`, `MessageHistory`, `PointerNotice` |

**The navigation bar's default pins** (mitcad#1582, mitcad#3249). A
command is pinned to the navigation bar by default only when it is
wanted one click away in every workspace and in sketches and has no
other place there: **Edit Parameters** (the parameter table, at home on
the Manage tab) and **Turntable** (View › Turntable, a toggle that shows
checked on the bar while the view turns), in that order, after the bar's
separator. A default pin is a pin like the user's: it can be dragged,
unpinned (and the unpinning is remembered) and pinned again; the defaults
apply only while the user has not changed the pins
(`NavigationBarPins::defaults`). A new default pin is added at the end of
the defaults, and this paragraph names it.

### States

A state describes an object, not a problem (see
[Messages and severity](severity.md#outcomes)).

| Term | What it is |
|---|---|
| **Suppressed** | A feature left out of the recompute, or a pattern's copy left out of the pattern (the pattern input *Suppressed*). |
| **Rolled back** | A feature after the timeline marker. |
| **Inactive** | A sketch constraint or dimension left out of the solve, or a component that is not the active one. |
| **Hidden** | Not shown in the view; still in the design. |
| **Failed** | A feature or command whose result is missing (an error). |
| **Warning** | A feature or command that ran with a caveat. |
| **Broken** | An annotation whose picks are gone (a warning). |

### UI names in user-facing text

The user guide, the help, the README, tooltips, status messages and
dialog texts name a control exactly as the user sees it in the default
interface, the Floating layout. The internal identifier of a control is
not a name for it.

- **Tabs and groups.** Their identifiers are upper case (`SOLID`,
  `BUILD`, `MANAGE`, `ASSEMBLE`, `SHEET PARTS`, `2D MILLING`). Every layout and frontend shows
  them in title case (`displayName()` in `app/framework/Ribbon.cpp`); a
  tab keyed apart from its caption (`MAKE_PRINT`, `MAKE_LASER`,
  `MAKE_CNC`) shows its caption (*3D Print*, *Laser*, *CNC*):
  write *the Solid tab*, *the Build tab*, *the 3D Print tab*, *the Sheet Parts
  tab*, *the Assemble group*, *the 2D Milling group*. The upper-case form belongs to code and to
  developer documents that quote the identifier in backticks. Docked has
  no exception.
- **Commands.** The command's label as its `CommandDef` gives it, with
  the same spelling and capitals: *New Component*, *Insert from
  Library*, *Create Components from Bodies*.
- **Menus.** The path as the menu bar shows it, with `›` between the
  levels: *Tools › Preferences*, *Tools › Libraries › Library Sources…*.
- **Dialogs, panels, inputs and settings.** Their title or label as
  shown: *the Projects panel*, *the Appearance page of Tools › Preferences*,
  *Ghost inactive components*.
- **Names in the Browser and the Timeline** as MitCad makes them:
  `Root`, `Component1:2`, `Body1`. A list of results that must tell a
  body's placements apart (Inspect › Interference) names a body in an
  occurrence after the occurrence's path name, as the model answers it:
  `Component1:2/Body1`; a body of the root by its name alone.

Do not force user-facing words to all capitals for visual styling,
including custom-painted titles and accessibility labels. Preserve the
control's normal spelling in every frontend, layout and theme: `Sketch`,
`Projects`, `Autoselect`. This does not change genuine acronyms (`CAD`,
`STL`, `CSV`, `BOM`), technical notation (`XY`, datum letters, units),
user-entered names or internal identifiers.

A change that renames a control changes the user-facing documents that
name it in the same change. Developer documents (`app/COMMANDS.md`,
`docs/architecture.md`, `reference/README.md`) may also use the identifiers, in
backticks.

The names **Design Settings**, **Recover Designs**, **Place Component**
and the **Component** design-policy preset follow these rules. The
policy's stored id remains `part`, and the placement command remains
`insert.mount_part`; saved designs, scripts and shortcuts keep working.

Developer examples and diagnostic log keys (the lines UI tests read,
such as `Part picker opened: …`) may retain uppercase identifiers or
historical names. User-facing descriptions use the control's current
label.

### Movement of components: Mode (mitcad#5279)

| Term | What it is | Not |
|---|---|---|
| **Mode** | The window's movement level: how its components move. One per window, chosen with the Mode button at the end of the Assemble group, shown in the project indicator while it is not Full. Written with a capital M where it names this control ("choose Joints under Mode"). | Not a *sketch mode* nor *a mode at the pointer* (above), which a text names in full; not *movement level* in user-facing text (that is the developer's word, `set_movement_level`). |
| **Play** | The level that keeps no change: drags pose components or show them moved along their joints, view only. | Not *view mode*, *preview* or *simulation*. |
| **Joints** | The level that keeps changes but moves components only along their joints, assembly constraints and rigid groups. | Not *constrained* or *kinematic*. |
| **Full** | The level that moves components freely, as without a Mode. | Not *free* in a Mode text; *Freely* is the policy's value. |
| **Movement** (Design Policy…) | The policy's setting that limits the Mode: *Freely*, *Along joints only*, *Posed only*; the stored values `free`, `joints`, `play`. | |

**The Mode button** is a command button whose click opens a menu of the
levels as checkable entries (`assemble.mode_play`, `_joints`, `_full`),
the window's level checked; the button itself is not checkable and shows
one icon whatever the level. A level the window does not allow is a
disabled entry whose tooltip says why in words (the policy, a read-only
window), never hidden, so that the menu always lists the three. A button
that chooses one of a few window-wide states takes this form: a menu of
checkable entries, and the state shown in the project indicator while it
is not the default (`Mode: Joints`), not on the button.

A refusal by the Mode names the Mode and what to choose instead ("The
Mode is Joints: … Choose Full under Mode to move this component freely."),
and a refusal by a policy names Design Policy… and its Movement setting.
