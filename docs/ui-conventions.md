# UI conventions

This is the one document for the conventions of everything the user sees
in MitCad: the words (terms), the text style, the notices and their
severity levels, the colors, and how the chrome is laid out and drawn
(spacing, corners, type, icons, the top bar, the toolbar panel, cards,
the bottom bar, buttons and states). The same thing is always said, shown and
colored the same way, in the Qt UI (on macOS too; the paused AppKit
frontend follows the same rules when it returns), in every layout,
in the user guide and in the README. A reviewer checks a new string, a
notice or a color against this page.

UI and UX work (a new or changed toolbar, panel, card, dialog, text or
color) follows this page; a reference picture or another program never
overrides it. That is about look, layout and text style, not vocabulary:
a field's established terms are kept (rule 14 of [Text style](#2-text-style)).
A new term, a new meaning for an existing one, or a new
convention (modes, toolbar groups, advanced options, a part of the
chrome) is added here in the same change that introduces it. The decisions behind this page were made by the
maintainers on 31.10.2026 (mitcad#852).

Contents:

1. [Terms](#1-terms): the program's name, the design hierarchy, words
   that are not synonyms, annotations, drawings, sketches,
   configurations, UI surfaces, states.
2. [Text style](#2-text-style): capitalization, ellipsis, spelling,
   verbs, messages, names, units, menu paths, one source per string.
3. [Messages and severity](#3-messages-and-severity): error, warning,
   information, success, hint and progress, the states that are not
   severities, and repairing older designs with Auto Fix.
4. [Colors](#4-colors): the semantic roles and their principles.
5. [The checks](#5-the-checks): the tests that keep the rules.
6. [Lists and trees](#6-lists-and-trees): the one compact indentation of
   every list and tree.
7. [Principles](#7-principles) of the chrome; how long a
   [context menu](#context-menus) may be.
8. [Spacing](#8-spacing): the 4 px unit and the spaces.
9. [Corners](#9-corners): the card radius and the control radius.
10. [Typography](#10-typography): the type sizes and section headings.
11. [Icons](#11-icons): their style and sizes.
12. [The top bar](#12-the-top-bar).
13. [The toolbar panel](#13-the-toolbar-panel): the workspace block, the
    tabs, the groups, a tab's own groups, one height; what goes on the
    toolbar and what in the Tools menu.
14. [Cards](#14-cards).
15. [The bottom bar](#15-the-bottom-bar).
16. [Buttons, pills, chips and toggles](#16-buttons-pills-chips-and-toggles).
17. [States](#17-states).
18. [Alignment](#18-alignment).
19. [What not to do](#19-what-not-to-do).

## 1. Terms

### The program's name

The program is **MitCad**, with a capital M and a capital C, in every
text a person reads: the documents, the UI, window titles, messages, log
lines, the installers, crate descriptions, comments and the HTTP user
agent (`MitCad/<version>`). *Mitcad*, *MitCAD* and *MITCAD* are not its
name.

- The lower-case `mitcad` is an identifier, not the name, and stays as
  it is: the `.mitcad` suffix, crates, targets and namespaces
  (`mitcad_bridge`, `mitcad::`), the executables (`mitcad`,
  `mitcad-cli`), the `MITCAD_*` variables, the bundle id
  `fi.nocodo.mitcad` and the references `mitcad#N`.
- A name that the program stores or that other programs read keeps the
  spelling it has until a change of its own moves it with a migration
  (mitcad#822): the Qt organization and application name, and with them
  the settings and the data, cache and autosave folders (`Mitcad/Mitcad`),
  the registry keys (`Policies\Mitcad\Mitcad`, `Mitcad.Project`), the
  install folders, the keychain service, the git trailers
  `Mitcad-Version` and `Mitcad-Format`, the release file names and the
  GitHub repository `mitcad/Mitcad`. Documents quote such a name as it
  is, in backticks.
- A document quotes the program's output (a message, a log line) as the
  program writes it, and changes with it.

### The design hierarchy

```
Project                 a folder; optional
└─ Design               one .mitcad file
   └─ Root              the root component
      ├─ Body
      └─ Occurrence     Component1:1
         └─ Component
            ├─ Body
            └─ Occurrence
               └─ Component
                  └─ …
```

| Term | What it is | In the code |
|---|---|---|
| **Project** | A folder with the marker file `.mitcad/project.json`. It holds designs, in folders of its own choosing, and keeps their versions. A design need not be in a project: outside one it is a single-file design. | `file::Project` (`core/model/src/file/project.rs`), `ProjectsPanel` |
| **Design** | One `.mitcad` file: one timeline and one root component with everything placed in it. When the file as such matters (paths, saving, linking), say **design file**. User-facing messages, Rust and MCP messages included, say *design*, not *document* or *model*. | `Document` (the design in memory), `file/` |
| **Component** | The thing that owns bodies, sketches, construction geometry and features, all in its own coordinates. The design itself is the **root component**, named `Root` unless renamed. Every other component is placed in the root or in another component by occurrences. A component that comes from a library is a **library component**; one that the Build tab places (a profile, a board, a connector, a fastener) is a component too. | `ComponentDef`, `ComponentUid` (`core/model/src/assembly.rs`) |
| **Active component** | The component that new sketches, bodies and features go into; every other one is an **inactive component** (ghosted when *Ghost inactive components* is on). Not an inactive constraint. | `active_component`, `ViewController` |
| **Occurrence** | One placement of a component in a parent component, with a rigid transform. Its name is the component's with a number, `Component1:2`. Several occurrences of one component share its definition, so a change shows in all of them. Components nest through occurrences: an occurrence of a component that itself holds occurrences places those again (a subassembly). | `Occurrence`, `OccurrenceUid` |
| **Body** | A solid, surface or mesh body of a component. In user-facing text a body made of open faces is a **surface body** (short: *surface*), never a *sheet*; a body of the sheet metal tools is a **sheet metal body**. What Reference Geometry collects (whole solids, surfaces, faces and curves of other bodies, or curves only) is one body too, one Browser row named as any body; *compound* is its internal form, not a UI word (mitcad#3360). | `BodyUid`, `BodyKind` (`Sheet` is the surface body; a body of curves only is `Empty`, its curves counted by `Kernel::free_curve_count`) |
| **Construction geometry** | Planes, axes and points made for reference: a **construction plane**, **construction axis** or **construction point** in 3D; in a sketch, the curves left out of profiles. Not a *datum plane*: *datum* is the datum label's word (ISO 5459). | `construction`, `Sketch::construction` |

The structure of components and occurrences is the design's
**assembly**. "Assembly" describes a design that has components; it is
not a level of its own, and MitCad has no separate assembly file.

### Words that are not synonyms

- **Part** does not mean component. Write *component* for the thing in
  the hierarchy, also for one that comes from a library, that the Build
  tab places or that a cut sheet lays out: **Components in This Design**,
  **Component Picker**, **Linear Component**, **Derived Component**, the
  **Component** column of the bill of materials and of the cut list. The
  one place *part* stays is **Part Number**, the identifier field of a
  component; a supplier's code for it is a **Supplier Part Number**.
  Stored ids keep their old spelling (`tools.library_parts`,
  `build.linear_part`, `derived_part`, `drawing.parts_list`): they are
  not user-facing. *Parts of a design* is the one other use, in the
  plural: what is chosen from a design to link, its occurrences and its
  root's bodies together (**Choose Parts…**, **Choose Linked Parts…**,
  mitcad#2130); one of them is still a component or a body by name.
- **Bill of Materials (BOM)** is the list of a design's components with
  their quantities, part numbers and suppliers: the Build tab's *Bill of
  Materials*, the tab of Components in This Design and the drawing's table. It
  is not called a *parts list*.
- **Instance** is not used in user-facing text; it is an occurrence, or
  for a pattern a **copy**. Internal code may speak of instances where it
  means the placements computed along each path from the root
  (`Assembly::instances`).
- **Copy**: a pattern's duplicate, also one left out of the pattern. A
  copy is not necessarily an occurrence: a pattern may copy faces, bodies
  or sketch geometry. Use **occurrence** only for a component placement.
- **Document** is the Rust type of a design in memory. User-facing text
  says *design*. *Document* is kept for an external format's own document
  and for general PDF or text documents.
- **Model** is not a level of the hierarchy, and not a place: what the
  3D view shows is **the 3D view** (*Close Drawing* "shows the 3D view
  again"). `core/model` is the name of the crate. **Model parameters**
  remains the name of feature-owned parameters.
- **Move** in space is **Move/Copy** (a timeline feature). A move in the
  structure, to another component, is **Move to Component…** (of bodies
  and sketches, and of an occurrence to another parent; its dialog has
  the same title) or **Move Features into a Component**; a menu does not
  name a structure move "Move to…" alone (mitcad#735).
- **Constraint** alone is the sketch constraint in sketch texts. The
  relations of components are the **joint** family (Joint, As-Built
  Joint, Rigid Group, Motion Link, Contact Set); the Assemble commands
  that relate faces and edges are **Constraint** (one at a time, its own
  button in the Assemble group) and **Constraint Set** (several, with
  limits) (mitcad#2293). Outside the Assemble group and the Joints
  folder, a text names them an *assembly constraint* where *constraint*
  alone could mean a sketch's. In a drawing's 2D drafting (mitcad#4753)
  a *constraint* is the drafting constraint: a **geometric constraint**
  or a **dimensional constraint** (its name `d1`, `ang1`, `rad1`, `dia1`;
  **dynamic** or **annotational**), never a *dimension*, which is the
  drafting entity a dimensional constraint can be converted from. Its
  commands are **Geometric Constraint**, **Dimensional Constraint** and
  **Delete Constraints**; its group's state uses the sketch's solve
  states (below), and the command line says how many constraints an
  edit removed with what they held.
- **Options**: the configuration's *Option* (below). A command's inputs
  grouped under a heading are named by their subject alone
  (*Thickness*), not "… Options".
- **Driven dimension**: a dimension that only measures. There is no
  *reference dimension*.
- **Delete** takes an item out of the design. **Remove** takes away
  only a grouping of items or a link to one, and the items stay: a
  selection set's own menu says **Remove Set**, a member's **Remove
  from Set** (mitcad#3268). Removing a grouping that holds items asks
  first, a Question dialog (it can be undone) that says the items stay,
  with the entry's own words on its default button.
- Importers keep the vocabulary of their source format (an `.ipt`
  part, a 3MF `Part`, a SolidCraft `Occurrence`) inside their own
  crate and map it to these terms where the design is built. Import
  reports and messages shown to the user use MitCad's terms, naming the
  source's term only where it helps to find the item in the source.

### Annotations

| Term | What it is | In the code |
|---|---|---|
| **Annotation** | A dimension, a leader note, a datum label or a feature control frame kept in the design and drawn in the view in its plane; listed in the Annotations window. The kept measurements of Measure are annotations: user-facing text no longer calls them *measurement objects*. | `Annotation` (`core/model/src/document/annotations.rs`; `Measurement` is its old name), `AnnotationsWindow` |
| **Dimension** | An annotation that shows a measured value: a distance, an angle, an offset, an axis or center distance, a radius or a diameter, with its prefix, decimals, own text and tolerance. Not a sketch dimension, which drives a sketch; this one only measures. | `MeasureKind` other than the leaders (`Note`, `Datum`, `Frame`) |
| **Leader note** | An annotation of text on an arrow to a face, edge or vertex. Short: **note**. | `MeasureKind::Note` |
| **Annotation group** | A name annotations share (`Manufacturing`), to show or hide them at once and to take one group into a snapshot. Not a timeline group. Short in the Annotations window: **group**. | `Annotation::group` |
| **Tolerance** | A dimension's permitted deviation: symmetric (±), deviations, limits (written as the largest and smallest size) or an ISO 286 **fit code** (`H7`, `g6`). | `Tolerance`, `iso286.rs` |
| **Datum label** | A letter (A, B, C …; never I, O or Q) in a square on a leader ending in a filled triangle on a planar face, an edge, a round face's axis or a construction plane or axis (ISO 5459): the datum feature frames refer to. Not a construction plane, axis or point. | `MeasureKind::Datum`, `Annotation::letter` |
| **Feature control frame** | A geometric tolerance (ISO 1101) in a row of cells: the characteristic's symbol (flatness ⏥, perpendicularity ⟂, position ⌖ …), the tolerance zone's width with Ø and Ⓜ or Ⓛ where they apply, and the datum letters in order; on a leader to a face or edge, or under a dimension. Short: **frame**. | `MeasureKind::Frame`, `GeometricTolerance`, `Characteristic` |
| **Material note** | A note on a body whose text is the body's material, written from the design so that it follows a change of the material (mitcad#1049). UI: *Material Note* (the Make tabs' Annotate group); *Material* in the Annotations window's Kind. | `MeasureKind::Material` |
| **Process note** | A note on a body whose text is its printer and process profiles and the print values set on the body, its occurrence or its component (`Printer: Bench / Process: Standard / Walls: 5`), written from the design (mitcad#1049). UI: *Process Note*; *Process note* in the Annotations window's Kind. | `MeasureKind::ProcessNote` |

### Comments

| Term | What it is | In the code |
|---|---|---|
| **Comment** | A note pinned to a feature, a body, a face, an edge, a vertex, a sketch's curve, point, constraint or dimension, a parameter or a free point, that tells an AI agent (or a colleague) what to change there: "make this hole an M6 thread". Numbered `C1`, `C2` …, shown as a numbered pin in the view and listed in the **Comments** panel. Not an *annotation* (a dimension or note of the design itself) and not a parameter's *comment* field. UI: *Comments*, *Add Comment*; in commands and the model `comment` (`add_comment`). | `Comment`, `CommentTarget` (`core/model/src/document/comments.rs`), `api/comments.rs` |
| **Open**, **Addressed**, **Resolved** | A comment's status: waiting for the work; done by the agent (or the user), with a **resolution** that says what was done; accepted by the user. **Reopen** makes it open again, with a reply that says why. | `CommentStatus` |
| **Orphaned** | A comment whose target is no longer found (a feature removed the face, the feature was deleted): it stays at its last known place until its target is found again or it is **retargeted**. A flag, not a status. | `Comment::orphaned`, `retarget_comment` |
| **Reply** | A message under a comment, by the user or an agent. | `CommentReply`, `reply_comment` |
| **Edit** (a comment or a reply) | Correcting a comment or a reply after it was written (mitcad#3549): its text, single images removed and new ones attached, in one undo step; its author, time, target, status and resolution stay. UI: the Comments panel's *Edit…*, the composer titled *Edit Comment 3* or *Edit Reply 2 to Comment 3* with a row per image and its own *Remove Image*, and *Remove Image* in the image viewer. Not *Retarget*, which pins it elsewhere. | `edit_comment`, `Document::edit_comment_entry` |

### Drawings

| Term | What it is | In the code |
|---|---|---|
| **Drawing** | A 2D drawing kept in the design, in the **Drawings** folder of the root or of a component; its sheets and views are definitions, drawn from the design when shown or exported. Not the export file, which is a PDF, SVG or DXF file of a drawing. | `Drawing`, `DrawingUid` (`core/model/src/drawing/def.rs`), `DrawingWorkspace` |
| **Sheet** | A page of a drawing: its size, orientation, projection method (first or third angle), title block and views. | `DrawingSheet` |
| **View** | A projection on a sheet: a **base view** of the design, a component or chosen bodies; a **projected view** from another view; a **section view** cut along a line on a view; a **detail view** enlarging a circle of a view; an **auxiliary view** square to a straight edge of a view (mitcad#5184). Not the 3D view, which user-facing text calls *the 3D view* where both could be meant. | `DrawingView`, `ViewKind` |
| **Break** | A band taken out of a view to shorten it, its sides moved together. A projected view in line with its parent takes the parent's breaks across the axis both share while **Inherit Break** is on (mitcad#4712). UI: the Break tool; a view's *Inherit Break*, *Break Start (mm)*, *Break End (mm)* (*Break N Start (mm)* with several) and *Remove Breaks*. | `ViewBreak`, `DrawingView::inherit_breaks`, `DrawingSheet::breaks` |
| **Close Drawing** | Leaves the open drawing for the 3D view. It replaces *Back to Model*: the design is not elsewhere, the drawing is a view of it. | `drawing.close`, `DrawingWorkspace::closeDrawing` |
| **Annotation** (on a view) | A dimension, a center mark or centerline, a leader note, a datum label, a feature control frame or a surface finish symbol on a drawing's view, its picks edges and faces of the design seen in the view; the same kinds of dimension, tolerance, datum and frame as the design's annotations. Broken when what it picks is gone. | `ViewAnnotation`, `AnnotationType` (`core/model/src/drawing/annotate_def.rs`) |
| **Pick** (on a view) | An edge, a point of an edge or a round face of a body that a click on a view finds, kept by its topological name so that the annotation follows the design. A *Line*'s or an *Arc*'s end (its center, start or end) drawn in a view keeps the point its click snapped to (an edge's end, a straight edge's middle, a circle's center) as such a pick and follows it; broken, in words, as an annotation is, when it is gone (mitcad#3323). A click snapped onto a centre line (a round face's axis seen from the side, a center mark's line, a centerline) keeps that point by its distance along the line (mitcad#5003). Line's second end drawn In the View Clicked turns onto 0°, 45°, 90° and their multiples, or along the last straight edge the pointer passed over or square to it, within 4°, the angle beside the pointer; a point snap and Snap to Grid win over the angle, Shift (Alt where the desktop leaves it) places it as clicked. A selected or hovered drawn line or arc is marked along its own path, not by a box; selected alone it shows a square handle (the handles' color) on each end (an arc's start and end), a drag on one moves that end alone, snapping as Line's clicks do, in one undo step (mitcad#5003). | `ViewPick`, `drawing_pick`; `SketchItem`'s `refs`; `ViewPick::along`; `DrawingSheetView::sketchEndAt` |
| **Center mark** | Crossed center lines through the center of a circle seen end on. UI: *Center Mark*. | `AnnotationType::CenterMark` |
| **Centerline** | The axis of a round face seen from the side, or a line through two centers or between two edges. UI: *Centerline*. | `AnnotationType::Centerline` |
| **Offset** (of a center line's end) | How far a center mark's arm or a centerline's end runs on beyond where it would end (negative: stops short), mm on the paper (mitcad#3466). UI: *Start Offset*, *End Offset*; a cross's *Left Offset*, *Right Offset*, *Top Offset*, *Bottom Offset*; *Link Ends* moves the opposite end with it. Not *length*, which a center line has from its picks. | `CenterReach`, `ViewAnnotation::reach` |
| **Drawing settings** | What every sheet of a drawing takes where its items have none of their own: decimals, text height, standard, center lines' pattern and reach, section letters' gap, new sections along their line, the dimension drag box (mitcad#3466), the grid and Snap to Grid (mitcad#4137), the Line Widths of its thin, thick and extra thick lines (mitcad#4683: *ISO 128*, *ASME Y14.2*, *Custom* with *Thin*, *Thick* and *Extra Thick Line Width*; the Standard does not set them). Its paper lengths are shown and typed in its **Paper Units** (mitcad#4580), *The Sheet's* (the shown sheet's Units, else the design's) unless the drawing chooses one; their labels name the unit in brackets (*Text Height (in)*) and the Grid's captions are in it, while every length keeps its size on the paper. UI: the sheet panel's folding heading *Drawing settings*; an item's *Use Drawing Settings*. Not the app's Preferences. | `DrawingDefaults`, `DrawingDefaults::paper_units` |
| **Half section** | A section view cut along its line from an outside edge to the symmetry axis, one half cut and the other as it is (Only Along the Line). UI: the Section View tool's *Half Section*. | `ViewKind::Section::bounded` |
| **Local section** | An in-place cut of a base or projected view within a closed boundary drawn on it, to a depth from the front of what the view shows, or through an edge, axis or hole center picked on a view across it (mitcad#3854): the cut faces within the boundary hatched, the rest of the view as it is. Not a section view, which is a view of its own. Its boundary is drawn as a thin line, the cut along it (mitcad#3589): *Freehand* (a thin wavy line through the clicks, the default), *Spline*, *Straight*, or *Sketched* (a closed loop of lines and arcs drawn in the view). UI: the Section View tool's *Local Section*, *Local Section Depth (mm)*, *Local Section Depth From* (*Depth Value*, *Picked on a View*) and *Local Section Boundary*; the view's *Local Section Depth From*, *Pick Depth Again*, *Draw Boundary Again* and *Remove Local Section(s)*. | `DrawingView::local_sections`, `LocalSection`, `BoundaryShape`, `LocalDepthRef` |
| **Offset section** | A section view cut along a line of parallel legs at different depths joined by steps across them, one view of every leg's cut along their common direction of sight, the steps drawing no line across the cut (mitcad#3954). UI: Section View's *Cut*: *Offset Section*. Not a broken-out section, which is a *Local section*. | `SectionPathKind::Offset`, `CutPath::Offset` |
| **Angled section** | A section view cut along two legs meeting at a bend at an angle (an aligned section): the view looks square to the first leg, the second leg's cut turned about the bend into its plane, shown in its true shape (mitcad#3954). UI: Section View's *Cut*: *Angled Section*; *Straight* for one straight line. | `SectionPathKind::Angled`, `CutPath::Aligned` |
| **Section arrow** | One of the two arrows at the ends of a section line on its parent, showing the direction of sight; dragged along its end leg, away from the view or closer, its letter following, the cut staying (mitcad#3954). *Look the Other Way* turns both. | `DrawingView::arrow_offsets` |
| **Section letter** | One of the two letters beside a section line's arrows on its parent view, each dragged on its own; not the section view's caption (*SECTION A-A*, its label). UI: *Reset Label Position* in its menu. | `DrawingView::letter_offsets` |
| **Auxiliary view** | A view seen square to a straight edge clicked on another view (its parent), along the parent's plane, so that a face the parent sees edge on there shows its true shape and size (mitcad#5184). It stands on its projection line, the line square to the edge, and slides along it; its parent carries a **viewing arrow** pointing along the direction of sight with the view's letter, and its label reads *VIEW A*. Not a projected view, which looks from one of a view's sides or corners. UI: the Auxiliary View tool, *Click a straight edge* in the status bar for another click; the view's *Letter* and *Look the Other Way*. | `ViewKind::Auxiliary`, `auxiliary_axes`, `DrawingSheet::aligned_direction`, `ViewArrowMark` |
| **Surface finish symbol** | ISO 1302's symbol on a surface: any process, material removed or no material removed, with its requirement (`Ra 1.6`). UI: *Surface Finish*. | `AnnotationType::Finish`, `SurfaceFinish` |
| **Edge break symbol** | ISO 13715's symbol on an edge or a corner of undefined shape (mitcad#3793): the type of the edge, a **passing** (`+`, material left beyond the ideal sharp edge: a burr, a rounding left in an internal corner), an **undercut** (`-`, material removed: a deburred or rounded edge, a relief) or either (`±`), with one limit or an upper over a lower limit, in the drawing's length unit; drawn by ISO 13715 whatever the drawing's standard. Not a fillet or a chamfer, which the design models. UI: *Edge Break Symbol*; its *Edge* (*Undercut (-)*, *Passing (+)*, *Passing or Undercut (±)*), *Size*, *Second Size*. | `AnnotationType::EdgeBreak`, `EdgeBreak` (`core/model/src/drawing/edge_break_def.rs`) |
| **Text note** | Text on a sheet without a leader. UI: *Text*. Not a leader note (*Note*). | `SheetNote` |
| **Hatch** (drawn in a view) | Hatch lines the user puts in a closed area of a view, the area its edges and the view's own lines and arcs close, its holes left out; found again around its point on every draw. UI: the *Hatch* tool (Geometry group), its *Angle* and *Spacing (mm)*. Not a section's **hatching** of its cut faces (*Edit Hatching…*, `hatches`). | `SketchItem::Hatch`, `drawing_view_sketch.rs` |
| **Sketch dimensions** (of a view) | The dimensions of the sketches a view sees square on, drawn from the sketches (retrieved). | `DrawingView::retrieved_dimensions` |
| **Model annotations** (of a view) | The model's own annotations a view sees square on, drawn from the model (mitcad#1406). | `DrawingView::model_annotations` |
| **Model items** | Sketch dimensions and model annotations together, as the Drawing tab's Model Items switches them on. | `drawing_model_items` |
| **Datum label** (on a view) | A datum label on a drawing's view; its letter is one of the same set as the design's datum labels. UI: the *Datum Label* tool, not *Datum*. | `AnnotationType::Datum` |
| **Hole table** | A table of the round holes a view sees end on, each tagged in the view (A1, A2, B1 by size, or numbered) and listed with its place from an origin, size, depth and thread. Not File › Export Drawing's sheet-wide hole table of its own. UI: *Hole Table*. | `AnnotationType::HoleTable`, `TableSettings` (`core/model/src/drawing/tables_def.rs`) |
| **Bill of materials** (on a sheet) | A numbered table of the components a view shows, with their quantities and what the design says of them; the drawing's own form of the design's bill of materials. UI: *Bill of Materials*; its kinds *First Level* and *Components Only*. | `AnnotationType::PartsList` |
| **Balloon** | A component's number in a bill of materials, in a circle on a leader to the component on a view. UI: *Balloon*. | `AnnotationType::Balloon` |
| **Custom table** | A table filled in by hand on a sheet (mitcad#5430): rows and columns of cells with their own texts, widths, heights, alignments and styles, nothing read from the design. UI: *Custom Table* (the Tables group's last tool); its panel's *Insert Row Above*, *Insert Row Below*, *Insert Column Left*, *Insert Column Right*, *Delete Row*, *Delete Column*. | `CustomTable` (`core/model/src/drawing/custom_table_def.rs`), a `SheetNote`'s `table` |
| **Text style** | A drawing text's **Bold**, **Italic** and **Underline**, any of them together; **Normal** with none, left out of the file (mitcad#5430). Shown as three check boxes one under the other in a row named *Style* (a field's *Label Style* and *Text Style*; a table's *Header Style*, mitcad#5247, alike), so that they fit a narrow panel, not as a list of combinations. Bold and Italic are the font's faces, Underline a thin line. | `TextStyle` (`core/model/src/drawing/text_style.rs`), `textStyleChecks` |
| **Column formatting** (of a table) | A hole table's, a bill of materials' or a bend table's column's own width, alignment and header, kept by the column (its key), not by its place or its header text, and the table's least row height (mitcad#4704). Widths and the row height are paper lengths, not scaled by the text height. UI: the table panel's *Column Order* (an order list with *Move Up* and *Move Down* beside it, as [A parameter form](#a-parameter-form)'s order lists; its label above it and the list with its buttons across the panel, so that a narrow panel leaves the list as wide as its rows, mitcad#4758), under it the selected column's *Column Header*, *Column Width (mm)* and *Alignment* (*Left*, *Center*, *Right*), then *Row Height (mm)*; blank lengths show *Auto*. On the sheet, the selected column's right border of a table selected alone is dragged to set its width (the resize cursor over it, a dashed line where it goes). After them and Title, *Header Row* (*Top*, *Bottom*) and *Header Style*, its check boxes *Bold*, *Italic* and *Underline* under the label as the *Columns* check boxes are, so that they fit a narrow panel (mitcad#5247). | `ColumnFormat`, `CellAlign`, `TableSettings::column_formats`, `row_height`, `header_row`, `header_style` |
| **Block** (of a table) | One of the parts a long hole table, bill of materials or bend table is split into, drawn side by side (mitcad#5522); not a *column*, which is the table's own column. Each block but the last holds the same number of body rows, and all have the same column widths; the first stays at the table's place, each next one goes beside the one before it. UI: after *Header Style*, *Split After Rows* (a number of body rows; blank shows *None*, one block), and while it is set *Repeat Header* (a check box, on by default), *Split Direction* (*Left*, the default, or *Right*) and *Split Gap (mm)* (blank or 0: the blocks share their border line). | `TableSettings::split_rows`, `repeat_header`, `split_side`, `split_gap`, `SplitSide` |
| **Sheet template** | A sheet's frame, title block and revision table as data: its fields filled in from the design (name, part number, material, mass, author, date, scale, sheet, revision, any property); and the format a new Bill of Materials, Hole Table or Bend Table on its sheets starts with, one per kind, without a free table's place (mitcad#5676). Built in (ISO, ANSI), the user's or a project's; a sheet keeps a copy. UI: *Template*, *Save as Template…*; *Simple Title Block* for a sheet without one; in a table's context menu *Save Format to Template* and *Apply Template Format*. | `SheetTemplate` (`core/model/src/drawing/template_def.rs`) |
| **Revision** (of a drawing) | A row of a drawing's revision table: its letter, description, date and author; the title block shows the latest one's letter. UI: *Add Revision*. | `Revision`, `Drawing::revisions` |
| **Release** (of a design) | A saved version of a design marked as its known production state (mitcad#3548), named (`R1`, `R2`, …) and kept in the project's history; the one marked last is the **current release**. A title block's `{release}` field shows it only for that exact design. Not a drawing's *Revision*, nor a MitCad release (a version of the app). UI: Version History's *Mark as Release…*, its *Release* column. | `ReleaseRecord`, `DesignRelease` (`core/vcs/src/releases.rs`) |
| **Cut sheet** | A drawing of its own kind that lays flat components out at 1:1 on a sheet of material and writes their outlines as DXF or SVG for cutting. UI: *Cut Sheet* (Create Drawing's Kind). | `CutSheet`, `Drawing::cut_sheet` (`core/model/src/drawing/cut_sheet_def.rs`) |
| **Component** (on a cut sheet) | A piece to cut out: a body seen square on to one of its planar faces, its outline the body's silhouette there. UI: *Add Components…*, *Add Copy*, *Delete Component*. | `CutPart`, `cut_sheet::silhouette` |
| **Orient In** (a base view's frame) | What a base view of one occurrence is turned in (mitcad#3661): **Component**, the component's own axes, so the view stays as it is wherever the component sits or turns in the assembly; or **Assembly**, the assembly's axes, so the view turns with it. A base view of the design, a component definition or chosen bodies is always in the assembly. Derived views take their base view's. UI: *Orient In* on the Base View tool's panel and a base view's panel. | `ViewFrame`, `DrawingView::frame` |
| **Linked view** | A view of a linked design's drawing placed on a sheet here (mitcad#3661): drawn from that drawing as it is saved, with its dimensions and annotations; only its place, scale and visibility are this sheet's. A source that is gone keeps its place with the reason. UI: *Insert Drawing View…*; its panel *Linked View N*; *Edit in Source Drawing* opens the linked design with the view selected. Not a copy: nothing of it is edited here. | `LinkedView`, `DrawingSheet::linked` |
| **Thread symbols** (of a view) | The lines a drawing view draws for a thread by ISO 6410 in place of its geometry (mitcad#4690): a view's own setting, on for a new orthographic view, off for a new isometric or shaded view, which then shows the thread as its edges show it. UI: *Thread Symbols* in the panel of a view that shows a thread, below *Shaded*, and in its right-click menu; a row only where it changes something, so the panel of a view without threads keeps its rows and widths. Not the thread itself, which the Thread feature or Hole makes. | `DrawingView::thread_symbols` |

**The drafting command line** (mitcad#4735). The 2D drafting commands of
a drawing's model space and its sheets' paper space run through one
command line, which a click in the view, MCP and the CLI drive the same
way. It is one line under the sheet, across the Drawing workspace, with
the drafting status buttons under it (below), and the user's alias file
is `drafting-aliases.txt` in the application's settings folder (both the
owner's decisions of 14.12.2026). It shows the running command's prompt, its default in `<…>` after
the prompt (`Next point <10,5>`, also gray in the empty field), and the
prompt's options as links (a click takes the option, as typing it does);
without a command it completes the drafting commands' names and aliases
as they are typed. The keys follow the classic command lines, since the
people who type commands know them:

- **Enter** takes what is typed (the default, or the command's end
  where it ends, when nothing is). **Space** is Enter too, except where
  the step asks for a text, where it is a space. Enter or Space with
  nothing typed and no command running starts the last command again.
- **Esc** ends the running command and keeps what it has done (the
  segments drawn stay); it is not Cancel of a dialog. A command started
  while another runs ends that one the same way. Each command, however
  it ends, is one step of Undo.
- **`U`** typed where no text is asked, or **Backspace** in an empty
  field, takes back the last value given (one polyline segment); in a
  field with text Backspace edits the text.
- **Aliases**: the classic one- and two-letter ones (`L` Line, `PL`
  Polyline, `C` Circle, `A` Arc, `M` Move, `CO` Copy, `RO` Rotate, `TR`
  Trim, `EX` Extend, `O` Offset, `F` Fillet, …); the user changes and
  adds to them in an alias file, a line `alias, command` each.
- **Transparent commands** (zoom, pan, settings) run during another,
  typed by name or with `'` before it (`'zoom`); the other goes on after
  them, its prompt back.
- **Object snap overrides** typed at a point step (`END`, `MID`, `INT`,
  `CEN`, `QUA`, `TAN`, `PER`, `NEA`, `NON`, …) hold for the next point
  only; `FROM` asks for a base point and an offset from it, `M2P` for two
  points whose middle it takes. Their prompts are shown like a command's.
- **Typed values** follow the drawing's units and formats (an inch
  drawing takes `12'6"`), angles counter-clockwise from the x axis
  unless the drawing says otherwise: `x,y`, `@dx,dy` from the last point,
  `@distance<angle`, `distance<angle`, and a length alone at a point step
  goes that far from the step's base point towards the pointer. `#`
  before coordinates marks them absolute, `*` the world's rather than the
  user coordinate system's.
- An option is typed by its name or a beginning of it only that option
  has, in any case; an option of the step comes before a snap or `U` of
  the same letters.
- A refusal is shown in words under the prompt and the step stays: what
  is wrong and what to type ("“x” is no point: type x,y, @dx,dy or
  @distance<angle."), naming no ids or coordinates but what was typed,
  as "What a text says" below has it.
- **Draw commands' prompts and options** (mitcad#4740) are the classic
  command lines' too, for the same reason: their names (Construction
  Line, Revision Cloud, Donut), their prompts (`Center point`, `Other
  corner point`, `Distance to other axis`), their options in title case
  (`3P`, `Ttr`, `Chamfer`, `Inscribed in circle`) and their defaults
  (Polygon's 4 sides, Donut's 0.5 and 1, Revision Cloud's arc length 15,
  0.5 in an imperial drawing's model space). Where the classic form
  leaves a choice open, the plainer one: an elliptical arc's angles are
  directions from its center, counter-clockwise as an arc's; a negative
  included angle runs clockwise, a negative chord length or radius takes
  the larger arc; a spline is drawn from its second point and changes
  with each point after.
- **A style's variables** (mitcad#5031; the owner's decision of
  15.12.2026): a command that makes a style current (Dimension Style, and
  each such command after it) sets a variable of the current style
  through one option, **Variable**: the same word for every kind of
  style, in the singular, after the command's other options (`Save`,
  `Variable`). Its step asks `<Kind> variable to set` (`Dimension
  variable to set`) and takes the variable by its DXF name in any case
  (`DIMTXT`), as the command that overrides it on single entities asks
  for it (`Dimension variable to override`); then `Its value`, the
  style's own value as the default. A name that is no such variable is
  refused in words and the step stays. The change is one undo step, and
  what the style draws is drawn again, except where an entity has its own
  value of that variable. At the style's step the option is typed whole
  (any case), since a beginning of it may be a style's name; a
  variable's name typed there that is no style's goes on to its value as
  Variable does. The option has no alias: aliases are the commands'.
- **Input history, U, Undo, Redo and variables typed** (mitcad#5228, as
  the ticket asked them in the established form). **Up** and **Down** in
  the field step through what was typed in the session, newest first,
  the field holding the text to run or edit; the completer's open list
  takes them first. With no command running **`U`** undoes the last
  command and **Undo** (*Number of commands to undo* <1>, *Mark*, *Back*)
  and **Redo** do what the window's Undo and Redo do, step by step through
  its own undo stack (inside a command `U` stays Back). **Variable**
  (`SET`) or a variable's name typed alone asks *New value for NAME* with
  the value as its default, in the DXF variable's name in capitals
  without `$`; a variable kept from a file and not used is shown, not
  set, and *?* lists them by wildcards. Line Type's options are *?*,
  *Load* and *Set*, Match Properties' *Settings* lists each property by
  its UI name (*Line Type Scale*, *Multileader*), and Units asks its
  formats one step each with the drawing's own as the default, the
  classic command lines' steps. Where the session's command history
  (prompts and answers) is shown in the Drawing workspace is not settled
  here yet (asked from the owner in mitcad#5239); the line
  keeps it and `drafting_commands` gives it.

**Layers** (the owner's decisions of 14.12.2026). One convention for a
sketch's layers and a drawing's 2D drafting layers (mitcad#4743: its
model space and its sheets' paper space), with the states' established
drafting meanings, since the people who draft know them:

- **Locked**: visible but drawn faded, snapped to, not edited. Both.
- **Visibility**: the eye, **On** and **Off** (off: not drawn), in both.
  **Freeze** (not drawn and not regenerated; the current layer cannot be
  frozen, a frozen layer cannot be made current) and, in a model space
  viewport, **VP Freeze** (frozen in that viewport only) are drafting's
  alone.
- **Color**: while a sketch is edited, its solve-state colors win over
  its layers' colors; a sketch not edited, and drafting always, draws an
  entity in its layer's color unless the entity has a color of its own.
- **Isolate Layer** turns the other layers off and locks them,
  **Unisolate** gives them back their states: both. **Layer Previous**
  (the states before the last layer change) is drafting's alone.

The rest is drafting's until sketches have the same parts:

- **Plot**: the layer is printed or not.
- **The layer list** (`DraftLayerList`, reusable: it knows no drawing)
  has two forms (mitcad#5543). **The drawing panel's** is compact and,
  as every panel list, never scrolls sideways
  ([Lists and trees](#6-lists-and-trees) rule 5): one line per layer
  without a header, from the left the current layer's mark
  (`layer-current`, its name in bold too; a click on the mark of another
  layer makes it current), **On** (the eye open or crossed out),
  **Freeze** (a snowflake or a sun), **Lock** (a closed or an open
  padlock), in a viewport's panel **VP Freeze** (a snowflake), each an
  icon a click turns and whose tooltip says the state and what a click
  does, then the layer's color swatch and its name, elided at its end
  with "…" to the room left, the whole name (and its description) in its
  tooltip. Its other columns are not in the panel: **Layer Properties…**
  (the layer tools' first row) opens the full list in a dialog of its
  own, which reads, from the left: Name, Current, On, Freeze, Lock,
  Color, Line Type, Line Weight, Transparency (mitcad#5224: in percent,
  read only), Plot, Plot Style only in a drawing of named plot styles
  (mitcad#5225; *Normal* for a layer without one), and VP Freeze only
  for a viewport, right after Name (mitcad#5347); there a state is a
  check box that a click anywhere in its cell turns (Qt's own toggle is
  off, so that a click on the box turns it once), and the dialog may
  scroll sideways. In both forms the click asks the model, and the answer
  fills the list again; the selected row is the inset accent band of a
  table's rows ([Lists and trees](#6-lists-and-trees)), never a filled
  row that hides its states. A name is edited in place (double-click or
  F2), layer 0's never. Selecting a row in the panel shows that layer's
  Color, Line Type, Line Weight, Transparency, **Plot** (a check box),
  Plot Style (in a named drawing) and Description below the list in
  place, without rebuilding the panel, so that the click that selects a
  row also turns the state it was on.
- **The current layer** is a choice at the top of the Layers section
  (*Current Layer*, mitcad#5543): each layer's On, Freeze and Lock icons
  and swatch before its name, a frozen layer offered but off (it cannot
  be made current); choosing one makes it current. It stays beside its
  label while the current layer's icons and whole name fit there, and
  otherwise goes under it across the panel ("A narrow form",
  below): its closed form never shows the icons without the name. On the
  ribbon it is the icon button with ˅ (see the ribbon below).
- **Colors** are drafting ink as an annotation's Color is (see
  [Colors](#4-colors)): named in words beside their swatch (*Red*,
  *Color 30*, a true color as its `#rrggbb`), the index colors 1 to 8
  in the choice, *Index Color…* and *True Color…* asking in a dialog.
  *ByLayer* and *ByBlock* are offered for an entity's color, line type
  and line weight, never for a layer's.
- **The Properties section** of the selected drafting entities shows a
  property they share chosen and one where they differ with nothing
  chosen (no *Varies* text of its own), as the selected annotations'
  Color does. On a locked layer its fields are off and a warning says
  why in words.
- **The Model tab's selection** (mitcad#5217) shows the same section in
  the drawing panel, titled with its count (*1 Entity Selected*, *7
  Entities Selected*), built again after each click, window, Quick
  Select or Esc; while a command asks for input the panel stays as it
  is (it follows the selection again once the command ends). The common
  rows are followed by **Transparency** (an editable choice: ByLayer,
  ByBlock, or a percent typed) and, in a drawing of named plot styles
  only, **Plot Style**. A selection of one kind adds that kind's rows
  after them, labelled in Title Case as the model names them (an
  attribute by its tag, a dynamic property by the block's label): a row
  with a list is a choice, another a field typed and set by Enter or by
  leaving it, a value worked out or read only plain text. A layer's
  Transparency is a field below its Line Weight in the Layers section.
- Labels are Title Case input labels (*Line Type*, *Line Weight*, *Line
  Type Scale*, *Show Line Weights*, *VP Freeze*); "line type" and "line
  weight" are two words in every text a person reads. An angle's label
  carries its unit, *Rotation (°)*, as a length's does.
- **The drawing panel's sections** (mitcad#5347). Layers, Named views
  and Properties are headings that fold, as Drawing settings is: the
  heading with its arrow, its rows hidden and shown again by a click,
  and the panel remembers each one's state while the drawing is open.
  The panel keeps its width, so its rows follow
  the narrow form of [A parameter form](#a-parameter-form): a label that would take more than
  45 % of the form or leave its control too narrow for its value goes
  above the control, 2 px over it, and wraps; a value is never elided.
  No label beside its field is wider than 45 % of the form, in any of
  the drawing panel's panels: a longer one there wraps within it, so
  that one long label does not narrow every value column.
  A switch is a check box that carries its own label (*Plot Line
  Weights*), never a label beside an unlabelled box. The layer tools
  are icon buttons in one line that wraps only where the panel is too
  narrow for them all (mitcad#5543; *Tool buttons in a panel* in
  [Cards](#14-cards)): New Layer, Layer Properties…, Make Current,
  Delete Layer, Merge Layers…, Isolate Layer, Unisolate, Thaw All,
  Turn All On, Unlock All and Layer Previous, each named with what it
  does in its tooltip; a command the ribbon offers too keeps the
  ribbon's icon. A field that waits for a pick (Match Properties
  From) shows a placeholder saying what to pick, and the entity it
  names is named by its place in the selection (*Selected Entity 2*),
  never by its handle. **The Model tab with nothing selected** shows
  *Model* as its title and the model space's own sections, **New
  Entities**, Layers and Named views, not a sheet's size, plot settings
  or Drawing settings; going back to a sheet's tab builds the sheet's
  panel again. New Entities (mitcad#5543) shows what an entity drawn
  next takes, each row editable and set at once as one undo step (the
  drawing's current variables): Layer, Color, Line Type, Line Type
  Scale, Line Weight, Transparency, Text Style, Text Height, Dimension
  Style and, in a drawing of named plot styles, Plot Style; Quick Select
  and Select Objects stand above them, side by side at the left of their
  row.
  **The Properties section's header** of the Model tab's selection
  (mitcad#5543) is a type filter (*All (5)*, then each type with its
  count, *Line (3)*; choosing a type narrows the selection to its
  entities), then Quick Select and Select Objects as icon buttons (the
  command line's Quick Select, and Select, which picks a new selection).
- **The panel's width** is 280 px until its edge is dragged, at least
  230 (mitcad#5543): at both no list shows a sideways scroll bar.
- **The command line's strip** keeps its height once a command has
  asked something: from then on its prompt's and its message's lines
  keep their room while they are empty, so the drawing area does not
  move as commands ask and answer (before the first, the strip is the
  field alone, leaving the panel and the sheet their room). It and the snap
  toggles under it line up with the bar above at both ends, clear of
  the window's edges (in the Floating layout the view margin, 12 px,
  also under the toggles, where the window ends; in the Docked one the
  status bar is under them). The version watermark keeps to the lower
  right of the drawing area shown, the sheet or the Model tab's, never
  over the command line. **The pointer's coordinates** stand at the drawing
  area's lower left on a line of their own, and the UCS icon's corner
  stands above that line, never over it.
- **The layer tools** (mitcad#5224) keep the established names: New
  Layer, Make Current, **Delete Layer** and **Merge Layers…**, Isolate
  Layer, Unisolate with **Thaw All**, **Turn All On** and **Unlock All**
  beside it, Layer Previous; a tool that would change nothing is off.
  The command line has them under their classic command words (`layer`
  and `LA`, `laythw`, `layon`, `layoff`, `layfrz`, `laylck`, `layulk`,
  `laydel`, `laymrg`, `laycur`). Delete Layer of a layer with entities
  asks first (proposed for the owner to confirm, mitcad#5224): a
  Question dialog, since Undo takes it back, saying the layer and how
  many entities it has, a *Move To* choice of the other layers (layer 0
  chosen), and the buttons **Move and Delete** (the default), **Erase
  and Delete** and Cancel. Merge Layers… is a dialog of the layers as
  check boxes (the selected one ticked) and an *Into* choice, its
  buttons **Merge** and Cancel. Where the layer states go in the panel
  (or a dialog) is not settled: until it is, they are the Layer
  command's *State* option.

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
sheet); its frame itself moves as a view does. A double-click inside it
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

**Drafting selection** (mitcad#4739). This rule is for 2D drafting only
(a drawing's model space and its sheets' paper space); the 3D view and
sketches keep *Modifiers of a selection click* (under
[The message band](#the-message-band)) as they are. Two click rules,
MitCad's the default:

- **MitCad's rule** is the 3D view's: a click replaces the selection,
  Ctrl + click (Cmd on macOS) and Shift + click add an entity or take a
  selected one out, a click on empty space clears the selection (with
  Ctrl or Shift held it keeps it), a window or a crossing replaces it
  (with Ctrl or Shift adds to it).
- **Classic drafting selection** (Preferences › Display, a check box
  beside the drawings' corner dots, off by default) gives the drawing
  areas the established drafting rule, since the people who draft know
  it: a click adds, Shift + click takes out, a click on empty space
  changes nothing, a window or a crossing adds (with Shift takes out).
  It changes nothing outside 2D drafting.
- In both, **Esc** with no command running clears the selection; with
  one running it ends the command first. A left drag past the click
  distance is a **window** from left to right (what lies wholly inside;
  a solid line) and a **crossing** from right to left (also what it
  touches; a dashed line), over a faint fill of the selection's color,
  as the sheet's box selection is drawn. **Tab** after a click on
  overlapping entities takes the next of them in the place of the one
  taken. An entity on a layer that is off, frozen or locked is never
  selected (a locked layer's entities stay drawn faded and snapped to).
- **At a command's selection prompt** clicks and windows add whatever
  the rule (Shift takes out), the prompt's default shows how many are
  selected, and Enter gives them, as the classic command lines do. A
  command started with entities selected takes them at once when its
  first step asks for a selection; any other command clears them.
- **Selected entities** are drawn over the ink in the selection's color
  (`Select`), a little wider than their lines. **Grips**, for up to 100
  selected entities, are small filled squares in the same color, the one
  under the pointer in `Hover`. A press on a grip with no command
  running starts Grip Edit there on the command line: the grip's place
  is asked first (Stretch), Enter goes on to Move, Rotate, Scale and
  Mirror about it, each also an option of the prompt and typed as any
  value (a distance towards the pointer, coordinates, an angle, a
  factor). The selection stays after Grip Edit.
- **Selecting by properties** (mitcad#5216): Quick Select (`qselect`)
  and Select Similar (`selectsimilar`) keep the established commands'
  names, steps and choices, since the people who draft know them, as
  command line steps with options: Quick Select's *Apply to*, *Object
  type*, *Property*, *Operator*, *Value* and *How to apply* in that
  order, each with the established default (Entire Drawing, or Current
  Selection when something is selected; Multiple; Equals; Include); an
  operator is also taken as its sign (`=`, `<>`, `>`, `<`, `*`). Select
  Similar asks its selection (taken at once when there is one) and keeps
  what it compares under its *Settings* option, each property an option
  that turns on or off, the prompt saying what is compared. They are
  transparent commands that run only with no command running or at a
  selection prompt; what they find is the selection, as a window's is,
  and the command line says how many they found. Whether the Drawing
  workspace also gets a Quick Select dialog or a panel section, and its
  layout, is the owner's to settle (mitcad#5216).
- **A dynamic block reference's own grips** (mitcad#5230) are drawn in
  the same colors and within the same square as the other grips, in the
  shapes the established programs give them: a filled square for a point
  or base point, two small arrows pointing apart along the parameter for
  a distance (linear, XY, a constraint's), a filled circle for a
  rotation, one arrow across the flip line pointing the way the flip
  goes for a flip, a triangle pointing down for a lookup or visibility
  parameter. A press on one starts Grip Edit there, as on any grip, but
  without its modes: a distance's grip asks *Stretch to point* and sets
  the distance there, snapped to the block's list (else its increment
  and range); a flip's grip flips at once; a lookup's or visibility's
  grip offers its rows or states as the command line's options under the
  parameter's label (*Visibility state* for the visibility parameter),
  the one the reference holds the default. Each is one undo step named
  after Grip Edit.

**The drafting modify commands** (mitcad#4741). The commands that change
entities (Erase, Move, Copy, Rotate, Scale, Mirror, Align, Array, Draw
Order) select first, on the command line's terms above, since the people
who draft know them:

- **Selecting** is its own step: `Select entities to <verb>` (the
  command's verb, lowercase); a click in the view adds the entity under
  it to the selection (mitcad#4739), which the view highlights, and
  Enter gives the whole selection to the command, as one step. A
  selection made before the command skips the prompt. Enter with nothing
  selected is refused in words. Every drafting command that selects
  works this way; a step that takes a single entity (`Entity to go
  above`, `Object to trim`) is a pick, one click, not a selection.
- **Points** are named by their role in sentence case (`Base point`,
  `Second point`, `First point of the mirror line`,
  `First destination point`); a second point's step has the first as
  its base, so that the view draws the rubber band from it.
- **Variants of a command are options of its value step**, not separate
  commands: Copy and Reference at Rotate's angle and Scale's factor,
  Displacement at Move's base point. An option taken once is not offered
  again in the same command.
- **Yes or No questions** are a choice step whose prompt is the question
  (`Erase the source entities?`) with the options Yes and No and the
  default Enter takes in `<…>`. The default keeps what is there and adds
  nothing unasked: No for erasing a source and for scaling while
  aligning; Yes where the command's purpose is the change (an array's
  items turned with it, aligned to its path).
- **Limits** a command keeps (an array's 100 000 entities) are checked
  when the value is given, before anything is made, and the refusal names
  the limit.

**The drafting entity pick** (mitcad#4742). A drafting command's step
that asks for one object (the object to offset, trim, extend, fillet,
break or lengthen) takes a left click on it in the drawing area: the
entity under the pointer within 5 pixels, with the point clicked, which
decides the piece, end or side the command acts on, as drafting has it.
No snap marker is shown and no snap applies at such a step (the click
picks, it places nothing); a click on nothing does nothing. The prompt
names what is picked in words (*Object to trim*, *Second line*), and a
refusal says why in words without naming the object (*No cutting edge
crosses the object where it was picked.*). Picking several objects into
a selection set is the selection's rule (mitcad#4739), not this one.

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
options; formatting inside a multiline text is typed as its codes for
now, until a toolbar of the editor is agreed. A multiline text in the
in-place field is shown **as it is drawn** (mitcad#5222): its
paragraphs' alignment, indents, tab stops and spacing, its spans'
fonts, heights, colors and lines, its stacks as their parts; what is
typed takes the format where the caret is, and formatting is given by
typing its codes, which stay codes. Multiline Text's options are the
established command's, in its order, at both corner prompts: *Height*,
*Justify*, *Line spacing*, *Rotation*, *Style*, *Width*, *Columns*; their
choices keep the established names (*Top left* … *Bottom right*, *At
least* and *Exactly*, *Dynamic*, *Static* and *No columns*, *Auto
height*). A multiline text's line spacing, background mask and columns
are rows of the Properties palette under its established labels (*Line
Spacing Style*, *Line Spacing Factor*, *Background Mask*, *Mask Offset*,
*Columns*, *Column Count*, *Column Width*, *Gutter Width*, *Column
Height*), typed as the palette's other rows; until the editor's
formatting toolbar is agreed they are set there. The toolbar (its rows
and controls) and formatting keys (bold, italic, a stack) are not
settled and are asked from the owner first.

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
No by Enter, as a command that may change much of a drawing does. The
Plot Style Table editor's layout is the owner's to decide (asked in
mitcad#5225); until then tables are made and edited through the
model's commands.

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

### Sketches

| Term | What it is | In the code |
|---|---|---|
| **Inactive** (constraint, dimension) | A sketch constraint or dimension kept in the sketch and drawn (pink), but left out of the solve until it is activated; an inactive dimension keeps its value. An import makes those its file does not meet inactive. Not *suppressed*, which is said of features and pattern copies, and not *driven*, which is a dimension that only measures. UI: *Activate*, *Deactivate*; the tooltip *Not applied: …*. | `Constraint::active`, `Dimension::active` (`core/sketch/src/lib.rs`), `sketch.set_active` |
| **Driven dimension** | A sketch dimension that measures and does not drive; a dimension that would over-constrain the sketch is added as one. Not a *reference dimension*. | `Dimension` without a value (`driven` in the JSON) |
| **Solve states** | **Fully constrained** (no degrees of freedom left), **N degrees of freedom**, **redundant constraints** (more than needed, consistent), **conflicting constraints** (they cannot all hold). Not *fully defined*, and not *over-constrained*, which does not say which of the last two is meant. | the solve status (`dof`, `fully_constrained`, `redundant`, `conflicts`; `core/model-api/src/sketch.rs`), `SketchPalette` |

In a 2D sketch, constraint symbols keep a fixed size as the view zooms.
Their rows stay close to the points or curves they belong to and leave
space for each symbol and dimension label to be selected individually,
also for the labels *Show dimensions* hides, so that a label the hover
reveals never covers a symbol and the symbols do not move.
A symbol never covers a curve or a point the user can pick (a circle's,
an arc's or an ellipse's center, a point on no curve, and with
*Show points* on every point): it keeps a few pixels clear of them, so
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
*Show constraints* is on.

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
the text's first line (mitcad#5437, [Alignment](#18-alignment)).

A command panel's list of picks (an input of several picks) has a ✕
beside it, *Remove highlighted row from selection*, that removes the row
chosen in the list; it is enabled only while a pick's row is chosen and
disabled (the [disabled look](#17-states)) otherwise, also beside a
target row's automatic scope, which is no pick (mitcad#5437). The ✕ on
the input's own line keeps *Clear the selection*. The list stays closed
until its ▸ (mitcad#4783) and closes by itself when its last pick goes.
For a command that applies each pick at once (Project, Intersect), the
pointer over a row highlights, in the hover's look, both the pick and
what that pick added to the open sketch, so that a projection lying over
its source still shows which row it belongs to.

### Configurations

The configuration words were decided by the owner on 2 November 2026
(mitcad#968); their texts follow this page's general rules. The code, the
JSON, the command names and the test logs may keep *Domain*, *driven*,
*closed*, *socket*, *cascade* and *moves*; user-facing text in the
configuration context does not. A *driven dimension*, slicer presets, a
table's rows in general and the other uses of these words outside
configurations are not affected.

| Term | What it is | In the code |
|---|---|---|
| **Configurations** | The design's configuration capabilities: its options, rows, rules and bindings; the design as a family of products. UI: the *Configurations…* window, the *Configuration* bar and panel. Not another name for a saved row, and not a configuration of the program (that is a preference or a setting). | `Configurations` (`core/model-base/src/configurations.rs`), `ConfigurationsDialog`, `ConfigurationBar` |
| **Option** | A user parameter included in the configuration. Its value is chosen by the user or calculated by a formula (*By formula*). Not a command's input or a setting, which user-facing text calls an input or a setting where both could be meant. | `Configurations::options`, `OptionReport` |
| **Row**, **configuration row** | A named, saved combination of option values. A row may also set other parameters (its *parameter columns*) and carry bill-of-materials data (designation, part number, supplier URL). *Row* within the configuration UI; *configuration row* where an ordinary table row could be meant (Components in This Design's column *Configuration Row*, which lists presets and rows alike). Not *configuration*. Where a row is chosen (the owner, 29 November 2026, partly reversing "not preset" of 2 November): an open table's row is a **Preset**, its chooser labelled *Preset*, a combination of no row *Custom*; a closed table (*Only these rows*) has no chooser where its options choose the row (`rows_by_options`: a row option, every row giving each one, no two rows of one combination), the row being shown read-only under the options (its designation, else its name), and else the *Row* chooser, *No row* for none. UI: the *Rows* tab (whose lead line says that without Only these rows a row is a preset), the bar's and the form's *Preset* or *Row* chooser, Derived Component's *Preset* or *Row*. | `ConfigurationRow`, `forms::RowChoice` |
| **Combination** | Option values considered together, such as Black and 1000 mm. An allowed combination need not have a saved row. | `configure` `values`, `RuleViolation` |
| **Possible values** | The option's defined values before configuration restrictions: a list, a range, the values of a table column, or no value limits of its own. Replaces *Domain* in user-facing text. With *Only these rows*, an option without limits of its own shows what the rows allow, *the rows' values (7)*, the values in its tooltip (mitcad#2691), not *free*. UI: the Options tab's *Possible Values* column, *Edit Possible Values…*. | `Domain`, `OptionReport::domain`, `configurations::rowValues` |
| **Allowed values** | The possible values left after the restrictions for the current choices: the rules, and *Only these rows*. Distinct from possible values: Length's possible values 300–2000 mm leave, after choosing Black, the allowed values 300–1000 mm under the rule *Black is short*. UI: the bar's choosers offer them; tooltips *Allowed values: …*, *Restricted by …*. | `OptionReport::allowed`, `restricted_by` |
| **Value** | The option's current text or evaluated number. Replaces the misleading Options column *Default*. UI: the Options tab's *Value* column. | `OptionReport::value`, `text`; `configurations::valueCell` |
| **Expression** | What determines a value; the value is its evaluated result. An unevaluated formula is never shown as the current value: a By Formula option's Value is its result, its expression in the tooltip. | `OptionReport::expression` |
| **By formula** | The option's value is calculated from its expression rather than chosen in the configuration controls; neither a chooser nor automatic adjustment sets it. A neutral state, not a problem. Replaces *Driven* for options. UI: the *By Formula* column, the tooltip *By formula: …*. | `OptionReport::driven` |
| **Default row** | The row used, for example, when a library component is inserted without another row chosen; automatic adjustment of a text option prefers its value. A real default, distinct from the current Value. UI: *Set as Default* (its name in bold). | `Configurations::default` |
| **Only these rows** | The checkbox that restricts the allowed combinations to the rows listed in the Rows tab; its tooltip "Allow only the combinations listed in the Rows tab". Unchecked, a combination must still keep to the possible values and the rules. Replaces *Closed*; user-facing text describes the restriction rather than teaching open and closed tables. The restriction's name in moves and refusals is *Only these rows*. | `Configurations::closed`, `CLOSED_TABLE` |
| **Rule** | A condition and the restrictions it puts on the allowed values or combinations. A rule narrows or refuses choices; it is not a formula or an assignment that computes a parameter. | `ConfigurationRule` |
| **Parameter column** | A row column that sets a parameter other than an option, such as a screw's diameter or pitch. Such a parameter is not a user-selectable option. UI: *Add Column…*, *Remove Column*. | `Configurations::parameters` |
| **Binding** | A property that follows a value, a condition or an expression. UI: the *Bindings* tab, whose filter is *Option:* (it filters the bindings by option). | `BindingEntry` |

**Describing the behaviour.**

- MitCad checks the options in their order and, when necessary, adjusts
  later values to allowed values. Say so in plain words; *cascade* is not
  a word users need. It is the options' order, not an order in which the
  rules run.
- An automatic value change is an **adjustment** (*adjust*, *automatic
  adjustment*), not a *move*. Move/Copy and the structure moves keep their
  words.
- **Refused** is a configuration change that was not applied, with its
  reason and rule. The levels ([Messages and severity](#3-messages-and-severity)):
  an automatic adjustment is Information, a refused change an Error, and
  By formula a neutral state.
- An incomplete rule's **empty place** (a **dashed place** when its look
  is meant), not a socket or a slot. Say the next action where it is
  known: *Choose an option*, *Enter a value*, *Add a condition*, *Add an
  action* (`emptyPlaceHint`). Dashed empty places stay distinct from the
  error and warning outlines and badges; their dashes are in the
  secondary text's colour (`TextSecondary`), at least 3:1 on both themes
  (mitcad#2691: the palette's Mid all but vanished on the dark one).
- A rule that warns (`warn`) allows the values; the Rules tab's lead
  line says that rules may warn, the palette lists warn under a heading of
  its own, *Warnings*, apart from the Actions that take values away, and
  the rules list marks a rule that warns with *warns* after its name in
  the secondary text (no status hue: it is no problem), its tooltip the
  messages (*Warns: …*). The list has no header row: its label *Rules*
  names it, and its second column (a problem's badge or *warns*) has no
  one word.

### Parameter forms

The words of a design's form (mitcad#2691,
[parameter-forms.md](parameter-forms.md)). The JSON keeps
`published`, `formula`, `overridden`, `driven` and `rows`; user-facing
text says:

| Term | What it is | In the code |
|---|---|---|
| **Form** | A design's published parameters as the person who uses the design sees them: a section per parameter group, a control per parameter, its help, the configuration's rows. UI: Edit Parameters' *Form* tab, *Form Properties…*. Not the sculpted body of the *Form* and *Edit Form* commands: where both could be meant, *parameter form*. | `ParameterForm` (`app/forms/`), the `form` query |
| **Published** | A user parameter that is on the design's form, by its own choice or its group's; the others are internal helpers. The ★ of Edit Parameters publishes a parameter. It replaces *favorite* (decided with mitcad#2691, as the model's `published` replaces `favorite`): the card that edits the published parameters' values is the **Published Parameters** card (*Favorite Parameters* before; its command and the Manage tab's button label *Published*), and the group at the top of Edit Parameters is *Published*. One card, not two (the owner, 29 November 2026): while the design has options or rows, the *Configuration* card (the Docked panel too) shows the form first, its rows' drop-down or the row shown, in place of its own choosers of those options, and the Published Parameters card is not shown. *Favorite* stays for the library's, the appearances' and the profiles' favorites. | `published` (`favorite` its old name in the JSON), `FavoriteParametersCard` (the code keeps the name) |
| **Form properties** | How a parameter or a group shows on the form: its label, help, widget, the condition it is shown under, a parameter's type and formula, a group's icon, whether it starts collapsed and the order of what is in it. UI: *Form Properties…* in the context menu of a parameter's or a group's row and of a field or a section on the Form tab, and its dialog *Form Properties of Width*. | `FormPropertiesDialog` |
| **Label**, **Help** | The name a field or a section shows instead of the parameter's or the group's own name, and the sentence shown as its help. Written by the designer and shown as written: the form never changes their case. | `label`, `help` |
| **Visible when** | The condition under which a field or a section is shown; a hidden one takes no room. Not *suppressed* or *hidden* in the Browser's sense. | `visible_when`, `visible` |
| **By formula** (a field) | A parameter whose value is its formula's, as an option's (above). A value typed on the form overrides the formula, which is kept; the field's reset button, *Back to the formula*, makes it By formula again. A field driven by another formula is read-only, its tooltip *By formula: …*. A state, not a problem. | `formula`, `overridden`, `driven` |
| **Preset**, **Row** (on a form) | The configuration's rows as Configurations (above) offers them: an open table's in the form's *Preset* drop-down, *Custom* for a combination of none; a closed table's row its options chose shown under the fields, read-only (its designation, else its name), with no drop-down; else the *Row* drop-down, *No row* for none (the owner, 29 November 2026). | `rows`, `row`, `closed`, `rows_by_options` |
| **Per occurrence** | A published parameter that an inserted design keeps for each occurrence (a label's text), not for the component: Form Properties' check *Per occurrence*. Edit Options… changes it in the occurrence it was opened on, its fields under their own heading *This occurrence (Cable box:1)*. | `per_occurrence` |
| **Bound** (an option on a form) | An inserted component's option that follows a formula of the parent design's parameters, set with the field's **fx** button: its field shows the formula in the one fx style. Not *By formula*, which is the option's own design's formula. | `bindings`, a formula in `parameters` |
| **All N occurrences**, **Only Cable box:1** | Edit Options' scope (*Apply to*) when the component has several occurrences: the component changes, or only the occurrence it was opened on, named as its Browser row names it (*Only this occurrence* where it has no name), which then uses a component of these values (an existing one when one has them). | `occurrence` of `set_component_parameters` |

**Where Used** (mitcad#3112). What a parameter controls is shown by one
read-only window, *Where Used* (its menu item *Where Used…* everywhere:
Edit Parameters' rows, every value field's right-click menu, a sketch
dimension's menu; not *Find Usages*, *References* or *Dependents*). A
use is named by its owner and its dimension, field or formula in words
(*Sketch1*, *Length dimension d1*, *Distance (d3)*, *Formula of depth*),
never by ids or a definition's slot; how it is reached is *Directly* or
*Through depth* (the parameters between, from the inspected one
outwards). Such a window only reads: it is no command and no undo step,
and it leaves the selection and an open command's inputs as they were.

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
| **Message band**, **message history**, **warning history** | Where the window's messages show and are kept (see [The message band](#the-message-band)); not the navigation bar. The warning history is the message history's warnings and refused actions alone, opened by *Show Warning History* while Warnings at cursor is on (mitcad#4510); the note beside the pointer is the *notice at the pointer*. | `MessageBand`, `MessageHistory`, `PointerNotice` |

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
[Messages and severity](#3-messages-and-severity)).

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
  shown: *the Projects panel*, *the Display page of Tools › Preferences*,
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

## 2. Text style

1. **Capitalization.** Title Case: command labels, menu items, push
   buttons, dialog and window titles, tabs, groups, command-panel input
   labels (a check box in a command panel or a palette is such an input:
   *Repeat Finishing Pass*, *Holding Tabs*; the maintainers, 4.12.2026),
   column headers. Sentence case: checkboxes and radio buttons in dialogs,
   Preferences and cards (*Use a 3D mouse*), form-row labels, section headings (inside dialogs, cards and side
   panels alike: *Ready to render*, *Saved views*, *Image*), tooltips,
   messages, placeholder text. A section heading is never forced into
   capitals, neither in its text nor by its font
   ([Typography](#10-typography)). One label is spelled one way everywhere it appears:
   a state or place a list, filter or tooltip names is in sentence case
   in every one of them, also as a menu entry (*Rolled back*, *Import
   notes*, *This design*, *My library*); inside a Title Case label it
   takes that label's case (*Components in This Design…*).
   Title Case keeps articles, conjunctions and short prepositions in
   lower case inside a label (*a, an, the, and, but, or, nor, as, at, by,
   for, from, in, into, of, on, onto, per, to, via, with*): *Save as
   Mesh…*, *Save as Copy…*, *Insert from Library*, *Move to Component…*,
   *Pitch from Walls*. The first and the last word are capitalised
   (*Save As…*, *Look At*).
2. **Ellipsis.** "…" (U+2026) on every command, menu item and button
   that needs more input before it acts (a dialog, a file chooser, a
   picker); never "...". The label is the same in the `CommandDef`, the
   menus and both frontends.
3. **Spelling.** American English in all user-facing text, labels and
   prose, the user guide and the README included: *color*, *center*,
   *meter*, *license*, *canceled*, *modeling*, *favorite*, *miter*,
   *gray*, *analyze*. A UK/US choice can come with localization. Stored
   ids keep their spelling (`centre`, `mitre`, `licence` in a library's
   manifest); search keywords may list both.
4. **Verbs.** *New* creates an empty object of its kind (New Component,
   New Design…); *Create* derives objects from others (Create Components
   from Bodies, Create Drawing…); *Add* puts an item into a list or set;
   *Insert* brings something from outside (a file, a library component);
   *Place* positions a component. *Delete* removes design objects,
   *Remove* list rows, *Clear* selections and contents. *Edit* opens an
   object for change (*Edit Parameters…*). *Export* writes another format
   (*Export DXF…*). *Reset to Defaults*.
5. **Messages.** A failure starts with *Could not …* and says what was
   not done and why ("Could not write %1: %2"); *Cannot …* only for
   something that is never possible. Full sentences with a period in
   status lines, panel messages and dialogs; tooltips without a period.
   `CommandDef` tooltips describe in the third person ("Starts a
   sketch…"); widget tooltips may be imperative. No "please", no
   apologies.
6. **Names in messages** are unquoted; a name that could be misread
   (empty, with spaces at its ends) gets curly quotes “ ”. Core messages
   follow the same rule once they reach the user: the name or id of a
   parameter, feature, component, body, table, material, library item or
   version stands unquoted (`unknown parameter d9`); a value the user
   typed that may be empty or misread, such as a text, a character, an
   operator, an expression or a word that is not one of the choices, gets
   curly quotes (`unexpected character “,”`, `unknown axis “q” (x, y or
   origin)`). Quotes that belong to a syntax stay as the syntax writes
   them: an expression's text literal (`'Black'`), a STEP string.
7. **Units and symbols.** A space before a unit ("12 mm"), "°" for
   angles shown to the user ("deg" only in expressions), "×" in sizes
   and counts ("200 × 300 mm", "3 × Wood screw"), "Ø" for diameters, the
   decimal point. A size in a message or a panel's line never breaks
   inside: its spaces are no-break spaces (U+00A0), in the model's
   messages too (mitcad#2691: "246 × 246 mm" broke after "246 ×"). A line
   that names a room smaller than what it is cut from says so ("within 246
   × 246 mm (the bed less the margin)"), not the bed's own name. A designation keeps its own form ("M10x1.5",
   "608 (8x22x7)" as a stored name).
8. **Menu paths and pages.** "›" between levels; a page as *the
   Diagnostics page of Tools › Preferences*. Shortcuts through
   `QKeySequence::NativeText`, never a hard-coded "Ctrl". A key sequence
   (keys pressed one after the other, mitcad#2095) is written as that
   text writes it, its keys separated by a comma and a space (*G, L*);
   where one command's several keys are listed and one of them is a
   sequence, the keys are separated by "; " (*G, L; F3*), else by ", ". A
   key that is the start of another is named with its command in brackets
   (*E (Extrude) is the start of E, X (Line) in the 3D view. Change one of
   them.*).
9. **The program's name.** MitCad in every message, window title and
   log line (see [The program's name](#the-programs-name)).
10. **One source per string.** The AppKit frontend takes labels from the
    `CommandDef` or a shared `tr()` source; no `@"…"` user-facing
    literals outside system menu items.
11. **Tooltips** say in one short line what the control is or does; the
    limits and the ctest `repo.tooltips` are in
    [the code conventions](development.md#code-conventions). A command
    disabled by a condition of its own says why in its tooltip while it
    is (`CommandDef::disabledReason`, mitcad#2446): "Flat Pattern View:
    the design has no sheet-metal body", a lowercase reason after the
    name. A menu whose rows are commands shows their tooltips
    (`QMenu::setToolTipsVisible`, mitcad#5524): the toolbar groups'
    menus, their submenus and split buttons' arrow menus show the same
    text as the command's button; a row that is no command sets no
    tooltip of its own and shows none. A tab's own groups
    (`Ribbon::createContentGroup`, the Render workspace's, mitcad#5582)
    show their menus' and submenus' row tooltips likewise.
12. **Counts** (mitcad#1758). A count goes into its text as `%n`, with the
    count given to `tr()` (`tr("%n face(s)", nullptr, faces)`), so that
    every language shows its own forms ("1 face", "3 faces";
    [translations](translations.md)); never with `.arg()` before a word
    whose plural is in brackets ("%1 face(s)"), which shows the brackets
    in every language. A text with two counts is made of parts, each
    with its own `%n`, joined by a text of its own. The model's messages
    (Rust, `core/`) have no `%n`: they write one whole message for one
    and for several (`a key of the new scan was not shown`, `{n} keys of
    the new scan were not shown`) or put the count after a colon (`files
    written: {}`); `repo.model-messages` refuses a count before a
    bracketed plural in them (mitcad#1759,
    [translations](translations.md#the-models-messages)).
13. **Mnemonics** (mitcad#2727). Labels and buttons keep their `&` for
    Windows and Linux, where the letter is underlined as the style shows
    it; on macOS, which has no mnemonic convention and where Qt takes no
    Alt shortcuts, no letter is underlined (the application's style
    answers `SH_UnderlineShortcut` with 0). A letter is used once on what
    is shown together (a dialog, a page of Preferences): Alt then goes to
    one control, not to two in turn (mitcad#3068). A label for which every
    letter is taken goes without one, with a comment saying so; a new
    control may move another's letter to free one. The test-driver step
    `expect-mnemonics-unique` checks a dialog, and
    `tools/ui-preferences-mnemonics-test.sh` every page of Preferences in
    both layouts.
14. **A field's established terms** (the maintainers, 3.12.2026). Where a
    trade has a settled word for a thing, MitCad uses that word, so that
    people who know the trade find it under the name they know: in CAM
    *stepover*, *stepdown*, *feedrate*, *finishing pass*, *lead-in*,
    *ramp*, *adaptive clearing*, *work zero*; in sheet metal *K-factor*,
    *bend allowance*, *relief*; in drawings *datum*, *section view*. A
    settled word is one the trade's literature or more than one tool uses,
    not one program's own feature name or brand: those are not copied, and
    other programs are not named in user-facing text. The word keeps this
    page's text style (rule 1, capitals and ellipsis), and where it sits
    (group, panel, order of inputs) follows this page, not another
    program's layout. A
    trade word that clashes with a MitCad term that means something else
    is a decision recorded in the [glossary](#1-terms) in the same change.
15. **Totals** (mitcad#4624, proposed for the maintainers to confirm). A
    value that adds up several picks is *Total* and the quantity in
    sentence case, as Measure's *Total length*: *Total length*, *Total
    area*, *Total volume*, *Total mass*, never *Total Length* or *Sum of
    lengths*. Where the selection has two kinds of things with the same
    quantity, the line says which it adds: *Total area of faces*, *Total
    area of bodies*. A total that misses a value says so (*Total mass:
    unavailable (a body has no material)*); a component of several
    materials is *Mixed*.
16. **Several selected items** (mitcad#5471, proposed for the maintainers
    to confirm). A panel that edits several selected items at once uses
    the single item's row names and controls. A value they share is shown
    as for one item. Where they differ, the row is blank: a drop-down has
    nothing chosen, a text field is empty with the placeholder *Varies*,
    a button that names the value says *Varies*, a check box is partly
    checked (a click checks it), and a row of icon buttons has none
    checked. A blank row changes nothing until a value is chosen or
    typed. The panel shows only the rows that every selected item has
    (a drawing selection's *Color*, mitcad#3188, older, also when only
    some take a color, and sets those; its *Text Color*, mitcad#5680, the
    same for those that write a text).

## 3. Messages and severity

Every notice has one of these levels, with one word, icon and color per
level on every surface and in both frontends. No level is signaled by
color alone. The model carries the level as data (mitcad#1040): a
`Notice { level, message, target, places }` of `core/model-base`
(`notice.rs`), with the levels `error`, `warning` and `info`; success,
hint and progress are the frontends' own.

**In sight when it comes** (mitcad#1884): a new error or warning in a
command panel higher than its page (a long panel in a low window) scrolls
the page just far enough to show its box, and the button under it, whole,
in the Docked and the Floating layout alike. The field that has the
keyboard stays in view when it is one the user types in (a value, a
name, an editable list of text), so the text being typed never leaves the
user's sight; what that leaves of the box out of view follows once the
keyboard leaves the field. A choice, a button or a list with the keyboard
holds nothing (mitcad#2118: the Operation choice at the top kept an error
below the page's view), and neither does a text field the latest change
was not typed in (one that got the keyboard when the panel opened, while
a choice, a check or a pick brought the error). A hint, progress, or the same message again does
not move the page, unless the same error comes again, OK off for it,
after rows shown above it moved its box (mitcad#2118, GitHub
mitcad/Mitcad#492: Operation Cut showed the Affected components list
over it): it is brought into view again. A page the user scrolled away
from a box that has not moved stays where it is. Nor does the page move while a mouse button is down: a
click on another field of the panel moves the keyboard there on the press,
and the page scrolls only after the release, so the click still lands on
that field.

**Busy without moving** (mitcad#1907, GitHub mitcad/Mitcad#361): a
command panel's preview being computed is a small busy mark, a spinner the
height of a line of text, just before OK and Cancel, never a message line:
a line that comes and goes with each preview makes the panel grow and
shrink while a handle is dragged, which draws the eye away from the
model. The mark keeps its room whether it shows or not, so nothing moves;
it shows only once the preview has taken about 300 ms, so quick previews
do not flicker it, and when previews follow one another (a drag) it stays
until the last has ended. Its tooltip and accessible name say what is
being computed ("Computing preview…"). OK stays disabled meanwhile. The
message shown before (a problem, a hint) stays until the result replaces
it. The same in the Docked and the Floating layout, and on every
platform. A preview, or a value typed for it, that waits for the model to
finish another job first (a refinement of the meshes, a change of
visibility) shows the same mark, its text "Waiting for the design to
finish computing…", until the preview takes over (mitcad#2118): the panel
never waits without a sign. Opening a design (mitcad#5211, proposed for
the maintainers to confirm) shows the wait cursor from the file chosen
(Open…, the Projects panel, a file given to MitCad) until the design is
shown in the view and the Browser, also after its computation has ended
while the window draws it; the progress dialog that comes after 400 ms
has the normal arrow over it, as it takes clicks, and the wait cursor is
back once it closes. The cursor goes once the open ends, also when it
fails or is cancelled, before the failure is said. The same in the Docked
and the Floating layout, and on every platform. A line that says something is being updated
(the Affected components list's "Updating affected components…") shows
only while it is; a preview that failed says why there instead. A
dialog whose chooser lists what the model reads off the UI thread (Choose
Parts' Preset or Configuration row chooser, mitcad#4336) shows the same
mark right of that chooser, its room kept, while the read runs ("Reading
the presets…"); the rest of the dialog stays usable, the chooser and its
note keep what they showed until the answer replaces it, OK waits for
the answer to what the dialog shows now, and Cancel stops the read.
The selection card outside a command (mitcad#4944, proposed for the
maintainers to confirm) reads its measurements off the UI thread too: the
card shows at once with its heading, owner lines, Create suggestions and
command hint; each measurement line still to come keeps its room (empty
lines), the same mark sits at the card's top right corner over its text
(no room of its own), its text "Measuring…", and once it shows, the first
waiting line of each block says *Measuring…*. The values replace them as
they come; a new selection drops the old reads. The same in the Docked and
the Floating layout.

**What a text says** (mitcad#1327, mitcad#1741; called "What a message
says" before it covered every text): the rules below hold for messages and
for every other text a person sees.

- A warning reports a fault in the result, never the internal method that
  built it. A fillet built as rings, with the faces' cut-outs cleared, or
  with the kernel's own tangent chains has no warning for that; it warns
  only where its result is faulty (an edge or a sliver left on a face it
  runs onto, a corner that folds back on itself), and a deviation no one
  can see (a three-fillet corner's 0.057 mm on a radius of 3) is no fault.
- A message says what is wrong in the design's terms, never with
  topological names (`E{…}`, `F4:side(…)`, `V{…}`) or sketch region keys
  (`r{…}`, mitcad#1334), which the user sees nowhere: "The fillet hangs
  0.06 mm past the edge of the face beside it.
  Check the result.", not "the fillet of edge E{…} reaches … past the edge
  of face F4:side(…)".
- The places a notice is about (faces, edges and vertices of a body, a
  region of a sketch, a point, a small box, an occurrence with every body
  it places, a joint as the pointer over its Browser row draws it) are its
  `places`, which keep
  the names for agents
  and logs. Where a notice is shown, the pointer over it paints its places
  in the view as the selection preview draws them, seen through what
  hides them and never picked, and moving away clears them: the command
  panel's message (the preview's made faces too), a Timeline item with
  its tooltip, a feature's Browser row, the Floating message band and the
  Docked status line, in both chromes. A place out of sight is painted
  all the same; the view does not move. The AppKit frontend does the same
  over its command form's message, Timeline item and Browser row
  (mitcad#1333). A result row of a command panel paints its own places the
  same way (Measure's distance, a position's point), and a result group
  that stands for several items paints them all while the pointer is over
  its header (mitcad#3702: Measure's *Chain (3 curves)*).
- The model takes the names out of a message built with them and puts
  them into its places, naming their kind in the text ("the fillet of an
  edge"); new messages are written without them from the start.

**The rule, complete** (mitcad#1612; the single written source, decided
in mitcad#1171, #1327, #1566 and #1587, not argued again): text shown to
a person never contains

- topological names: `E{…}`, `V{…}`, `F3:side(…)`, and bare ones such as
  `F1:top`, `F35:end` or `F1:side0`;
- sketch region keys: `r{…}`;
- internal ids: a sketch's `k5`, `p15`, `c14`, `r2`, `t3`, a feature's
  `F57`, a body's `F2.b0`;
- coordinates: `(28.28, -28.28, 202)`, a sketch's `(1.5, -2)`.

That holds for every place a person reads it, not only messages
(mitcad#1741): the status bar and the Floating message band, notices, the
selection card (the idle card: a selected profile is "Profile of
Sketch3" with its area and perimeter, never its region key), the command
panel's rows and lists, labels and cards, Timeline and Browser rows and
their tooltips, every tooltip, menus, dialogs and window titles, sketch
refusals, and export and import errors ("a face could not be triangulated
(its surface: plane)", not "… F1:side0 (cylinder)"). An item is named by
its kind and its owner's name (`pickListText`,
`CommandContext::itemText`, `sketchItemCard`), never by
`SelectionItem::logDescription()`, which is for logs, keys and agents. The message says what is wrong in words: "the chamfer
reaches exactly to the far edge of the face beside it, so that face would
end in a point; make the chamfer a little smaller or larger". The place is
painted while the pointer is over it, through the error's places (faces,
edges, vertices, points).

- **A failure is structured.** The model's `FeatureError` (in
  `core/model-base/src/notice.rs`) holds the `message` a person reads,
  its `places`, and the `detail` for agents and the log: the same
  sentence with its names, ids and points. The geometry kernel throws
  the same with `placed_error`
  (`geometry/include/mitcad/geometry/user_error.hpp`). As text it travels
  as the message and a last line `[placed: {…}]`. The application shows
  only the text before that line (`userText`, `app/framework/Json.hpp`)
  or a notice's `message`, never a model `error` string as it is.
- **The raw `error` is the agents'.** A command's `error`,
  `failed_features[].error`, the `timeline` and `feature` queries and the
  log keep the full detail with names, ids and coordinates, plus
  `places`. MCP results lead with the short cause in `error` and keep
  the full text in `error_detail` beside it (mitcad#1897, the command
  reference's "Errors"). Nothing that tells an agent which edge is lost:
  it moves to the detail and the places.
- **"A message that says where" means places that say where.** A ticket
  (also an older one, as mitcad#1185-#1260) that asks for an error that
  names the edge or the point is done with places and an MCP detail,
  never with names or a point in the message.
- **The guard.** `notice::user_text_leaks` finds what may not be shown;
  in the model's tests `Notice::new` and `FeatureError::new` assert that
  none is left (the `strict-user-text` feature), and
  `core/model-tests/api/src/user_text_guard_tests.rs` runs failing cases
  (a chamfer or fillet too large, a thread, sketch conflicts, an export)
  and checks every shown message. A scan test over `geometry/src/*.cpp`
  refuses thrown text that names an edge or a face, or prints a point,
  outside `placed_error`; one over the 3D sketches' sources refuses a
  message that names an id or a source outside `notice::said` and its
  kin, and `sketch3d_user_text_tests.rs` checks their refusals as written
  (mitcad#1644). Old texts and imported ones are still cleaned on
  the way (bare names and body uids become words, a coordinate tuple a
  point place), but new messages are written plain from the start.
- **The guard over the UI** (mitcad#1741). Every Linux UI test reads all
  the text the application shows after each step
  (`app/framework/VisibleTextGuard.cpp`, with `MITCAD_TEST_TEXT_GUARD`
  set by `tools/ui-test-lib.sh`): labels and rich text of panels and
  cards, buttons, tabs, read-only fields and text views, the status bar
  and the message band, every shown widget's tooltip and shown tooltips,
  the rows of item views in sight (the Browser) with their tooltips,
  shown menus, window titles and the Timeline's cells. A topological
  name (`E{`, `V{`, `F3:side`, `F1:top`), a region key (`r{`) or a bare
  internal id as a whole word (`F57`, `F2` of `F2.b0`, `O3`, `k12`,
  `p15`, `c4`; not a function key, `Ctrl+F6`, `(F6)`, `F2` alone,
  `double-click or F2`, `F2 renames it`) fails
  the test with the widget's object path and the text ("Identifier in
  visible text: …"). Fields a person types in are theirs and not read.
  `tools/ui-visible-text-allow.txt` allows a token only where it is a
  test's own typed data, each entry with its reason; a text the
  application makes up is fixed instead. `repo.ui-strings` refuses
  `logDescription()` inside a `tr()` text's `.arg()` chain or a text
  setter's arguments.

| Level | Qualifies when | Examples | Word in the UI |
|---|---|---|---|
| **Error** | The result is missing: the work stopped, and the user must act to get it. | A feature that produces nothing; an export not written; a configuration change refused; a file that cannot be read; conflicting constraints; a sketch that did not converge. | *Failed* for features and commands, *Refused* for configuration changes, *Could not …* in messages |
| **Warning** | It ran, but something is wrong or left out; the user should check it. | A fillet that lost some of its edges (one that produces nothing is an error); a partial or fallback import; skipped import items; a broken annotation; geometry outside the build volume; overhangs; redundant constraints; an export that dropped textures. | *Warning*; *Broken* for annotations |
| **Information** | A neutral fact that needs no action. | "Done.", an option adjusted automatically to an allowed value, an import note, unmet inactive constraints. | none |
| **Success** | Only where the user asked for a check and the answer is yes. | "Connected", "fits", "up to date" after Check for Updates. | ✓ |
| **Hint** | The next step of a running command; not a severity. | "Pick a face", the mode banner. | none |
| **Progress** | Work in progress; not a severity. | "Computing inspection…"; a panel's preview being computed is its busy mark, not a message | none |

**A pick still to be made is a hint** (mitcad#4890, GitHub
mitcad/Mitcad#1648). A command panel that waits for a pick says so as a
Hint, plain gray text without the box, the icon or *Failed*, in the
command's own words ("Select edges of the face."), on the status line
too, with OK off; never as an Error. That holds whether the row needs
its picks (its `min`, which also makes it read *Select*, not *None
(all)*) or the command's build names the empty row in its message. A
row whose picks are of the wrong kind or body, a value the command
cannot take and a refusal by the model stay Errors at once, so that the
preview and the message agree before OK; errors are not held back until
OK is clicked. A click on an item the active row refuses, when the row
has no words of its own for it, puts what the row wants on the status
line again.

**States are not severities.** *Suppressed*, *rolled back*, *inactive*,
*hidden*, *pending*, *driven* (a dimension) and *By formula* (an option)
describe an object, not a problem; they are drawn as states (dimmed,
struck, dashed) and never with error or warning colors or icons.

**Where the levels come from.** A feature's level comes from one
function of the model (`feature_level`, `feature_notices`): failed an
error, built with warnings a warning, an import note alone information
(it no longer makes the feature a warning or counts as one). The
queries give a feature's `level` and `notices`, and its `error` carries
only a failure. Command and query results list their warnings as
`notices` (the old `warnings` key stays for one release). The importers
map their outcomes onto the levels: what came in as asked is
information, partial, fallback, skipped and not imported items are
warnings (with a count), an item of which nothing could be built is an
error; their own words stay in the report's rows. The import report's
rows each carry a status of their own (mitcad#1893,
`core/import-base/src/report_status.rs`), drawn as the success check, the
warning or the error badge with its meaning as the tooltip: an item
skipped for a reason other than the file's own (suppressed, rolled back,
without geometry) and a body missing or not valid are errors there, a
body within 0.01 % of the file's volume matches it. A broken annotation is
a warning; a sheet metal body's invalidation an error and its blockers
warnings; a sketch that did not solve an error, its redundant
constraints a warning, its unmet inactive constraints information.
`core/model-api/src/reference/core.md` ("Notices") has the JSON.

**One presentation per level** (`app/framework/NoticeLevel.hpp`, read by
the Qt chrome and the AppKit chrome alike):

| Level | Icon (Qt badge / AppKit SF Symbol) | Word | Color role | Message band | Command panel |
|---|---|---|---|---|---|
| Error | red circle with "!" / `exclamationmark.circle.fill` (the one error symbol) | *Failed* | error | icon, word and text, until closed or the next command | in a box of the error fill (#fbe3e3, dark #4a2025) with the icon and *Failed:* |
| Warning | yellow triangle with "!" / `exclamationmark.triangle.fill` | *Warning* | warning | icon, word and text, 10 s | in a box of the warning fill (#fff1c8, dark #4a3a14) with the icon and *Warning:* |
| Information | blue circle with "i" / `info.circle` (where an icon is needed: an import note's timeline badge) | none | secondary text | text, 6 s | plain gray text |
| Success | green check / `checkmark.circle.fill` | ✓ | success | icon and text, 6 s | plain text |
| Hint, Progress | none | none | secondary text | text, 6 s | plain gray text |

Presentation rules:

- Every error and warning carries an icon or a word as well as a color.
- A warning stays a warning on every surface (status line, Floating
  message band and its history (Qt and AppKit), command panel, Browser,
  Timeline, selection card, tooltips, the render view's messages, the
  Configurations window's cells and the Rules page's status line, the
  Annotations window); the issue buttons' reveal shows a feature at its
  own level.
- In the command panel an error or a warning sits in its highlight box
  the panel's width, kept while the problem lasts (until the value is
  fixed or the selection changes); hints and progress stay plain text.
- **The required-pick prompt above the fields** (mitcad#3467, Blend
  Curve; `CommandDef::pickPromptAbove`): a deliberate exception to the
  hints' secondary text for the Hint that says which selection input is
  still to be picked ("Select Curve 1."). It sits under the panel's
  title, 4 px below it, above the fields, in the window's primary text
  (`Text`, the theme's role in light and dark, never a literal white) at
  body size in DemiBold, wraps in a narrow panel and follows the picks:
  the next input's prompt once one is picked, gone once every input has
  its picks, back when a pick is cleared. Its words are the Hint's own and
  it is not shown again among the messages under the fields. The same in
  the Docked and the Floating layout; a frontend without the place keeps
  it with the messages. Only the commands that ask for it; every other
  hint stays plain gray text under the fields.
- A confirmation of something that cannot be undone (delete, discard
  changes) is a Warning dialog; any other question is a Question dialog
  (informational on macOS); an error (a file not read or not written) is
  a Critical dialog, shown once.
- A confirmation that ends what a tool keeps editing as one whole, so
  that the tool no longer edits it, is a Warning dialog too, even though
  Undo takes it back (mitcad#4578: editing one feature of a Build mount on
  its own turns the mount into separate features). It is asked every
  time, with no "do not ask again"; the title names the action ("Edit on
  Its Own"), the text the item, the informative text what is lost and
  what Undo does; its buttons are the action's word (**Continue**) and
  **Cancel**.
- **A design's file that someone else edits or changed** (mitcad#5170).
  A change of the open design's file on the disk is a Warning in the
  message band, once for each change, and nothing is read again unasked.
  A save that would write over such a change is a Warning dialog with
  **Overwrite**, **Save As…** (the default) and **Cancel**. A lock someone
  else holds opens the design read-only with the read-only window's banner
  and a dialog titled *Edit Lock* that names them, their computer, since
  when and when they were last active, whose default keeps the design
  read-only; **Take Over** is in the dialog and in the banner. A lock that
  cannot be taken never stops editing: an Information message says so.
- Every export and import reports its warnings the same way: a status
  line warning with the count, and the details in its report.
  Send to Slicer's report (mitcad#4397) is its last line with the count,
  *Sent 1 plate to Bambu Studio. 1 body on its print bed face. 2
  warnings.*, never the warnings themselves in the band or the status
  line, and **Send Details**, the import's Details view, with that line
  and the warnings one per line; the message history's row of the line
  opens it (the band's message itself has no Details… button: a button
  would keep it from fading, and a send's warnings are no question
  waiting for an answer). A warning about a slicer's settings names
  them by the key table's plain names and counts the rest (*Nozzle
  diameter and 3 other settings: …*, *3 settings: …*), never a raw key;
  a warning only says what is wrong with the result and what to do, not
  how the export left something out on purpose (the preset's
  bookkeeping it never writes).
- A drawing's fonts substituted or not found (mitcad#4903) are reported
  the same way, once when the drawing opens: one status line warning
  with their count, *4 fonts of the drawing substituted or not found.*,
  never a message per font, and nothing when every font is there; its
  row in the message history opens **Font Substitutions**, a line per
  font saying what it is drawn with and why (*simplex (text style
  Title): drawn with romans.shx, a font of its family.*), the fonts not
  drawn apart, then the font folders. File names of fonts are what the
  user looks for in the folders and appear there, not in the warning.
- A drawing's external references not found when it opens (mitcad#5192)
  are said the same way: one status line warning with their count, *1
  external reference of the drawing not found.*, a sentence of its own
  for those not loaded for a loop, nothing when every one was loaded;
  neither the references' names nor their paths are in it.
- Update and chat notices use the levels: an update that was not
  installed is an error, never shown as a success.
- The message band's times are its own (below), the same in the Qt and
  the AppKit chrome (mitcad#1098).
- **A drawing view out of date** (mitcad#3649: a whole design's or
  component's view that does not show placements added since, or whose
  recorded bodies are gone) is a Warning on each of its surfaces, the
  same words everywhere ("8 bodies not shown", "1 recorded body gone",
  counts with `%n`, never names): on the sheet a marker beside the view's
  box, a button with the warning's triangle and the words on the warning
  fill with the warning's text and ring (`WarningText`, `WarningFill`),
  the same size at any zoom, put clear of the other views, their labels
  and the annotations (above the box at its left first, then at its right,
  beside it at its top, below it), its accessible name the words; a click
  on it selects the view and scrolls its panel to *Update from Model*,
  which takes the keys. The view's panel says it in the warning's box; a
  view projected, cut or enlarged from it says so and offers *Select Base
  View*; the sheet's tab, the inactive ones too, and its row in the
  Drawings card carry the warning's triangle with the count in their
  tooltip and accessible name; the status line says it once. *Warn When
  View Is Out of Date* (on by default) turns all of these off for one
  view; the query still reports it. Exported files carry no marker unless
  *Include View Warnings* is checked (the Export menu, off by default and
  at every start), for review copies.

**An acknowledged warning where it is shown** (mitcad#1935, mitcad#3956):
a feature's warning the user acknowledged stays readable but no longer
claims attention. In a list or a menu it is dimmed (its icon grayed, the
words marked "acknowledged"); in a panel that shows the warning's text
(the Sketch Palette) the row keeps its place and its details: the words
"Acknowledged warning:" before the text, in the secondary text
(`InfoText`), the warning's triangle grayed, a link still a link, so the
level is never told by colour alone. Where a warning can be acknowledged
in a panel, a compact secondary button under the rows it covers, reached
with Tab, says so in the existing words (**Acknowledge Warning**, then
**Show Warning Again**), and each of those rows offers the same in its
right-click menu; the button's tooltip says how many warnings it takes
together. Warnings of the same panel that are not the feature's (a
sketch's redundant constraints) and errors keep their level and look.

### Repairing older designs: Auto Fix

The maintainers, 5.12.2026 (GitHub mitcad/Mitcad#1180). When a fix
changes what MitCad writes into a design, designs saved before the fix
can still hold what the older version wrote: a Mirror's repeated
symmetries, a reference a sketch change renamed. Their repair is always
**Auto Fix** (mitcad#1223; *Auto Fix* in `app/COMMANDS.md` and
`core/model-api/src/reference/README.md`):

- The design keeps a warning that says in words what is wrong, and the
  warning offers Auto Fix where every warning that Auto Fix can fix does
  (the feature's tooltip, its timeline and Browser menus, the warnings
  badge).
- Auto Fix writes the repair into the definition in one undo step and
  says what it changed; the design's shape and intent stay as they were.
  What it cannot change without changing the result stays, with its
  warning, and Auto Fix says what is left.
- No command, button or dialog of its own for one kind of older fault
  (no "Clean Up Mirror Constraints"), and no repair written into the
  definition unasked when the design opens or computes. Reading an older
  file format (defaults for fields it lacks) is not such a repair.
- A change that fixes what MitCad writes says in the same change how
  designs saved before it are repaired, by this rule.

### The message band

Where the window's messages are shown and kept (mitcad#1042,
`app/framework/MessageLog.hpp`, `MessageBand.hpp`):

- **Place.** In the Floating layout, a band right above the timeline,
  as wide as it and at least as high, room for two lines of text. The
  other cards end above its row while the band shows a message or a
  stub; with neither, the row is free (mitcad#3203). No message box appears under the
  button or the field that was used: a command panel shows its own
  errors in its own message box.
- **Content.** The level's icon and word (*Failed:*, *Warning:*), the
  text in the level's color role, wrapped to two lines and only then
  elided at the end (the whole text in the tooltip), and a close button:
  the shared close mark (Icons, "The close mark") on the cards' flat
  small button, in the middle of the row as the icon and the text are, for
  a message on one line or on two (mitcad#2182). The stub has no close
  button: a click on it opens the history.
- **Lifetime by level.** A hint, progress, information or a success
  shows for 6 s, a warning for 10 s. An error stays until the user
  closes it or starts the next command: a command with a panel, a tool,
  or an edit of a feature; an action (Undo, a view, Save) leaves it, but
  another design clears it (below). A
  message of a lower level does not replace an error or a warning that
  shows; it goes to the history only. A newer message of the same or a
  higher level replaces it.
- **An error goes with its source.** An error raised by something that is
  open only for a while, a sketch's inline value editor, a sketch tool, the
  sketch itself or a command panel, goes when that closes (mitcad#1621):
  the editor closed or its value taken, the tool ended or another one
  chosen, the sketch finished, the panel's OK or Cancel. It turns into the
  stub, and the Docked status line is cleared too; the history keeps it.
  An error that the closing itself raised (a tool that ends on its own
  failure) stays, as it says why. Errors from elsewhere (a failed feature,
  an import, a refused file) keep the rule above.
- **An error put right goes** (mitcad#2181). When the cause of a shown
  error has been fixed, the band does not keep showing it, neither in
  full nor as the stub (the band shows nothing until the next message),
  and the Docked status line is cleared of it; the history keeps it,
  marked *(put right)*. A refused command on a parameter (add, set,
  rename, delete, from Edit Parameters or a field) is put right by the
  next successful command of the Parameters dialog or of a parameter
  field; a failed feature's error by the feature computing again (an
  undo, a changed parameter, an edit). Any other refused model command
  (mitcad#3715: Reorient Design, from its dialog or an agent's MCP call)
  is put right when the same command next succeeds on the same target:
  the same feature, object or component it acts on, or the whole design
  for a command on the design. Its success on another target, another
  command, Save or another action leaves the error, by the lifetime rule
  above. A dialog that previews a command (Reorient Design) shows a
  refused preview in its own details, not in the band, and only its OK
  counts as the command's success; Cancel leaves no error behind.
- **What an agent sees of it** (mitcad#4286). An AI assistant reads what
  the band shows, in full or as the stub, with its text and level
  (live MCP's `ui_state` `message_band`, [docs/mcp.md](mcp.md#the-message-band)),
  apart from the status line, which a later message replaces while an
  error stays. An assistant may close the message shown in full as the
  close button does (`ui_close_message`): the same stub, the same
  history, the log naming the agent; nothing else about the band is
  open to it.
- **Checked before, not refused after** (mitcad#2181). A dialog that adds
  or changes what the model checks (Add User Parameter's expression)
  checks it while it is typed: the problem in words under the field, the
  part it is about marked in the field (the wavy underline in the error
  colour that Edit Formula marks its error with), and OK disabled while
  it is wrong, so the dialog does not close on something the design
  refuses. Expression errors say what is wrong and where in words ("The
  expression of cabinet_lenght uses table_lenght, which is not a
  parameter. Did you mean table_length?"), never a parser's byte offset,
  and a refusal that names its parameter is not prefixed with the name
  again.
- **A hint about the design view stays in the design view** (mitcad#3542).
  The Start page has its own guidance under its title; a hint that tells
  what to do in the 3D view (the new design's "Create a sketch to start
  modeling…") does not show in the band or the Docked status line over
  the page: the page takes it away when it shows (the history keeps it),
  and it comes back when the page is left for the same empty design.
  Notices about the window itself (conflicting saved shortcuts), warnings
  and errors stay.
- **Hints can be kept out of the band** (mitcad#4535). Preferences ›
  Display › *Show hints in the message band*, on by default; off, a hint
  (the Hint level: a tool's or a drag's prompt, a command's *Done*) goes
  to the history only and the band goes on showing what it showed (in
  full, its stub, or nothing). It is decided once, where the band takes a
  message (`MessageLog::add`), never per caller. Every other level, a
  message with a button and a sketch's notice (what an action did, at
  whatever level it was raised) still show; the Docked status line, which
  does not cover the view, shows every hint as before. View › Message
  History is where the hints kept out are seen; no second list of them
  is made.
- **A message's button.** A message carries one button at most (Update,
  Open Linked Design, a sketch refusal's Replace, mitcad#2090): beside
  the close button in the Floating band, after the message in the Docked
  status bar. What it does is one undo step, and it checks first that what
  the message was about is still as it was. A message with a button does
  not fade; one raised by a source goes with that source, as its error
  does, and its button with it.
  **A message with details** (mitcad#4397: a send's warnings behind
  their count) is no message with a button: it keeps its level's
  lifetime and stub, and its row in the message history, in both
  layouts, ends with *Details…*, which stays whole while the text gives
  way to it, and opens the details when clicked (the row's tooltip says
  so; the history closes). Where the details are only a list of what an
  export or an import says, they go there rather than onto the band.
  **One exception: the linked-source notice** (mitcad#3617). The notice
  of an edit refused on a linked component (*part is linked from
  part.mitcad*) carries two buttons where its linked design can be edited
  here: **Edit in Place** before **Open Linked Design**, the same kind of
  button side by side, in the same places in both layouts (the second
  button the message's own, the first right before it); the text gives
  way to them in a narrow window, so that both stay whole and reachable.
  Edit in Place shows only where the context menus offer it (a linked
  design, not a library part, a file the user can read, a window that is
  not read-only) and for a linked design known for sure (its uid, or the
  one component the refusal's name and path match); it checks the
  component and the window again when pressed. Every other message keeps
  one button.
- **Modifiers in a running tool.** Shift held with the step that finishes
  a tool's action (the click that adds a constraint, the Enter that
  accepts a dimension's value) means "at once", as Shift + click does in
  command inputs (mitcad#451, mitcad#2090): what a button would offer
  after the step is done in it. Not Ctrl (it adds to the selection and is
  Cmd on macOS) and not Alt (it orbits in some mouse schemes and opens the
  menu bar).
- **Modifiers of a selection click** (mitcad#3607). With no tool or
  command running, Ctrl + click (Cmd on macOS) and Shift + click add an
  item to the selection or remove a selected one, in the 3D view and in
  sketch mode alike, and on empty space keep the selection. Shift in a
  sketch also reaches what the Selection Filter's empty rows hold
  (mitcad#217); the two meanings go together, never one instead of the
  other. A running tool's Shift is the "at once" of the bullet above.
  In a command, a selection input of one item keeps a plain click's
  meaning (the item replaces its pick, then the next input takes the
  clicks); where several items of one kind make sense in it as a set,
  Ctrl + click (Cmd on macOS) adds an item to that input or takes it out,
  whichever input takes the clicks then (`InputDef::ctrlAddsKinds`,
  mitcad#4419: Measure's Selection 1 and its several edges). Not Shift,
  which is "at once" there. Where a command measures from one pick to the
  next, Ctrl + click (Cmd on macOS) may chain instead, by the state the
  user sees (mitcad#5069: Measure): while the second input of a pair holds
  a pick, a Ctrl + click moves that pick into the first input and puts the
  clicked item in the second (`CommandDef::ctrlClickChains`); while the
  second is empty or hidden, Ctrl + click adds to a set as above. The two
  meanings never apply to the same click. A plain click on empty space
  changes nothing in a command, except where the command clears its picks
  for an easy reset (`CommandDef::emptyClickClears`, mitcad#5069: Measure
  only, which changes nothing in the design and keeps every measurement
  in its History): there every pick of the shown inputs goes and the first
  input takes the next click. Ctrl + click, Shift + click and a left drag
  from empty space (the window selection) keep their meanings there.
- **A drag that chooses many places at once in a command** (mitcad#3997).
  The view's window selection (a left drag past the click distance, where
  the navigation scheme leaves the left drag free) gives the active
  selection input the items inside, as before. Where the places to choose
  lie on a plane of their own (a grid's cells), the command takes the left
  drag on that plane instead (`CommandDef::dragPlane`): the block it holds
  follows the plane's own directions, not the screen's, from what is under
  the press to what is under the pointer, so that it never skews with the
  view; no screen rubber band is drawn, and while the button is held the
  block is drawn on the plane in the hover colour, with the places it
  cannot take in the error colour, as the zones are drawn. Place
  Component, placing by a foot, takes a drag pressed on a grid: let go,
  the free cells of the block where the footprint fits are added to the
  chosen cells. A press and release without a move stays a click; Escape
  drops the drag without choosing. Such a drag only chooses; it never
  makes anything by itself (Place does), and it adds no modifier or mode
  of its own; orbit, pan and zoom keep their buttons and keys.
- **Points a command placed, dragged along their face** (mitcad#4145).
  Where a command's points lie on a face (Curve on Face's fit points),
  they are marked on it, numbered in their order, in the input's colour,
  and a left drag pressed on one moves it over that face under the
  pointer (`CommandDef::itemDragged`: what a click would pick there), the
  preview following; off the face the point stays where it was on it last.
  Let go, the point stays (one step of the panel's Undo); Escape puts it
  back; a press and release without a move stays the click it was. A
  click on the previewed curve between two points inserts one there. A
  condition the face cannot hold is said in the preview's error, in
  words, the face and the place painted when the pointer is over it.
  **A point something else holds** (mitcad#4413, an end held at another
  curve's end) is marked where the preview puts it, as the model holds it
  (taken from the preview, never worked out again in the panel), not where
  it was clicked; it is not dragged or taken out while held, and shows at
  its click again once it is free. **An end point dragged onto another
  curve** (the first or the last point; `CommandDef::itemDragKinds`): over
  a curve, an edge or a point, the point waits where it was on the face,
  and where the pointer is within 8 pixels of that curve's nearer end (or
  of the point) the pick's provisional marker (*A pick's marker*, below)
  stands there with the point's number; let go there, the point snaps on
  and the end is held there in the plainest way (Coincident), its target
  filled, so that a stronger condition can then be chosen. One step of
  the panel's Undo, which also gives the end back its condition and
  target.
- **Where the next one would go** (mitcad#3997). A command that chooses
  several places by clicks shows, under the pointer, where a click would
  add the next one, in the hover colour, or in the error colour where it
  cannot go (the reason in the card or the log, in words), redrawn as the
  pointer moves from place to place without a preview. A pick's marker
  under the pointer that cannot go there (`PreviewMarker::refused`,
  mitcad#4873: Hole's Ctrl held over another face) is drawn in the
  error colour with the reason as its label, and the click there changes
  nothing of what was placed. Ctrl held hides a feature's preview and its
  handles (mitcad#1421), but not the picks' markers: they say what a
  Ctrl + click does there. A preview that
  follows the pointer over a surface keeps following on that surface's
  plane across its gaps, holes and small faces, and stays where it was
  shown last when the pointer leaves it; it never jumps back to a default
  place (the origin) once it has shown a real one.
- **A running command's own key** (mitcad#3654, `InputDef::viewKey`): a
  command may give one of its check boxes a plain letter that reverses it
  while the pointer is over the 3D view and no field is being typed in
  (BUILD › Connector's Flip: F), so that the preview can be turned without
  leaving the view. The command takes the key before the window's
  shortcut of that letter only then; with the pointer over a panel, a
  field typed in, a menu or a dialog open, the key is the shortcut's as
  before. The check box's tooltip names the key. No modifier: Ctrl, Alt,
  Cmd and Shift with the letter stay the shortcuts'.
- **Space held over an overlay that can be moved** (mitcad#3347): while
  the 3D view itself has the keyboard focus and the pointer is over the
  orientation cube's corner (the view or the corner's own buttons, not a
  panel over the view), Space held makes a left drag anywhere on the
  corner (the cube, its house, an arrow) move the corner instead of
  orbiting or clicking; the view takes Space then, so a running tool (the
  Blocks tool's Rotate 90°) does not act on it. Whenever another widget
  has the keyboard focus (a list's check box, a button, a text entry, a
  dialog, a menu), Space stays that widget's, and only the corner's
  handle moves the corner. Space is otherwise given no held meaning in
  the 3D view: a Space the user binds to a command keeps working away
  from the cube.
- **Modifiers of a mouse gesture** (mitcad#3225). A mouse gesture (the
  right button dragged in one of eight directions and released, running
  the command the user gave that direction) is the plain right drag where
  the navigation scheme leaves it free, and Ctrl + right drag (Cmd on
  macOS) where the right drag moves the camera (`mouseGestureKeys`). Ctrl
  is no exception to the rule above: it is taken only with the right
  button, and only for a drag past the click distance, while no command or
  sketch tool runs, so it never changes what a click does (Ctrl + click
  still adds to the selection, Ctrl + right click opens the context menu);
  and Alt and Shift stay out of it for the reasons above (Alt orbits or
  zooms in some schemes, Shift + right drag pans in the right-orbit
  schemes). The camera's bindings come first: where a scheme (a Custom
  table) binds both right drags, there is no gesture, and Preferences says
  so. A gesture shows its guide under the pointer once it is a drag, names
  the command the release will run there, and runs nothing when it is
  released near its press, cut off by Escape or another button, or points
  at a direction without a command or at one not available now.
- **No empty start.** A message built from what was typed names the typed
  text only when there is some: an empty value says *Enter a value.*, never
  *: Enter a value.*
- **Stub.** When the message fades or is closed, a dimmed one-line stub
  of the latest message (its icon, word and text) stays in the band's
  place, which keeps its height, so the cards above do not move. A click
  on the stub opens the history. Only a problem (a warning or an error)
  or a message that came with a button leaves a stub: a routine notice (a
  hint, progress, information or a success without a button, such as an
  export's confirmation or a command's *Done*) leaves nothing when it
  fades or is closed, and the band frees its row and gap for the cards
  above it, the navigation bar moving down above the timeline
  (mitcad#3203). Its way to the history is View › Message History (below),
  which does not depend on the band or on the navigation bar.
- **History.** The session's messages, newest first, each with its time,
  its level's icon and its text (a message repeated at once is one row
  with a count), at most 500, in memory only. A message about a feature
  selects the feature when its row is clicked, without saying its error
  again. Esc or a click elsewhere closes it. In the Docked layout the
  status bar keeps its line (the level's icon and the text, until the
  next message) and its history button opens the same history.
  **View › Message History** opens it in either layout whatever the band
  shows: a message in full, the stub or nothing (mitcad#2864); a way to
  the history never depends on what the band shows.
- **Warnings at the pointer: the one opt-in exception to Place**
  (mitcad#4510, GitHub mitcad/Mitcad#1576; `framework/PointerNotice.hpp`,
  `MainWindowPointerNotice.cpp`). With **Preferences › Display › Warnings
  at cursor** on (off by default; **Show for** a duration in ms, 1000 by
  default; **Position of warning** Close or Auto, Auto by default; both
  enabled only while it is on), a warning the window posts, and an action
  the edit guard refuses (an error whose text is the window's
  `changeBlockedReason` or `readOnlyReason`: Rename from a Browser row or
  a timeline item while a sketch or a command is open), also shows in a
  notice beside the pointer that asked for it: the same text, level, icon
  and word as the band (`noticeLevelText`), on the level's fill
  (`noticeFill`) with its color as the border, `kControlRadius` corners,
  in the app's theme, read out as an alert; a tool-tip window that takes
  neither the focus nor clicks and closes after its time. The pointer's
  origin is captured before the action runs: the press or the context
  menu that asked for it (a menu's entry counts from the right click that
  opened the menu; a floating panel's button from its press), with the
  row or item under it; else the pointer over one of the window's own
  windows while the application is active. **Close** puts the notice as
  near the pointer as it fits, clear of the pointer (an arrow down and
  right of its hot spot, a cross around it); **Auto** also keeps it clear
  of a protected region, the row or item the action was for with a
  margin and a zone of 96 × 48 px around the click. The nearest place
  above, below, right or left wins, moved along its edge to stay within
  the usable area of the pointer's display (a second display, another
  scale). Without an origin or without room the notice is not shown and
  the message keeps its usual place only. A warning shown at the pointer
  leaves the band its stub at once (logged `(at pointer)`); an error, a
  refusal too, keeps its persistent presentation in the band and the
  Docked status line, and a message with a button never goes to the
  pointer. The history records each message once, under the same rules
  (a refusal is marked, `MessageEntry::refusal`). A command panel's own
  message box is unchanged. While the option is on, the 3D view's, the
  Browser's and the Timeline's context menus end with **Show Warning
  History** after a separator: the warning history, the history's rows
  limited to warnings and refused actions, newest first, titled
  *Warnings*, in a frameless tool window of its own (not a popup) at the
  right click on its display, at most 520 px wide (as Command Search),
  as high as its rows up to 60 % of the display; its header drags it
  within the display; Esc, a click outside it or another application
  closes it.
- **What the Docked status bar shows has a place in Floating**
  (mitcad#2864). The summary of a recompute the user asked for
  (Recompute All: the count and the time) is a hint in the band and the
  history, under the rules above; the summary after every other command
  stays on the Docked line only, as it would fill the history. The
  OpenGL renderer of the Docked readout is in Help › Diagnostics.
- **Another design.** Starting, opening or otherwise replacing the
  window's design (New, Open, Open Recent, a file from the system,
  recovery, an import into a new design) clears the band: its message,
  an error too, and its stub go, and the band shows nothing until the
  next message (mitcad#1174). The Docked status line is cleared the same
  way. The history keeps the messages.
- **A missed click is a hint.** A click that picks nothing (a drawing
  pick off the views or away from their edges, a light aimed at no face)
  says what to click as a hint, which fades: it is no error and shows no
  *Failed:*.

### Work that arrives while a command is open

Work the user started elsewhere and that arrives while a command's panel,
a sketch or Create Sketch's plane pick is open (a Component from Web
download, files dropped on the window; mitcad#2281; a design dragged from
the Projects panel onto the 3D view, mitcad#2428) is neither refused nor
ignored, and no dialog asks to close the command:

- **Beside an inspection: at once.** A command that changes nothing in the
  design (`CommandDef::changesNoDesign`: Measure, Interference, Section
  Analysis, Print Analysis) stays open; what arrives comes in as from
  Idle, one undo step each, and the inspection checks its picks again and
  shows its result for the new bodies. What would start a command of its
  own afterwards (Move on a download) starts when the inspection closes.
  `CommandDef::inspect` (a panel's result) and `closeOnly` are not this
  marker: design-changing commands set them too.
- **Beside a command that changes the design: it waits, said in words.**
  A feature command, a sketch or the plane pick keeps its inputs; what
  arrives waits and the place that took it says so as a hint (the
  browser's note under its page, the message band for a drop): *`<file>`
  comes in when `<command>` is finished or canceled.* (`the sketch` for a
  sketch). When it closes, OK or Cancel, the waiting work comes in, in the
  order it arrived, and anything it starts (one Move on the last download)
  starts once.
- **Nothing is lost while it waits.** A download that waits is kept (a
  copy of its own) until it comes in; only a design closed or replaced
  before drops what waited for it, and that is said (*`<file>` did not
  come in: the design it waited for was closed.*). A drop on the 3D view
  keeps the place worked out at the drop: it goes in where it was
  dropped, however the camera turned while it waited (mitcad#2527).
- **Empty means empty.** A note calls a file empty only when it has no
  bytes; a file that cannot be read says that.

### A form open across a sign-in

A form that is not modal and that a sign-in or a sign-out changes (Send
Feedback…, whose route follows the MitCad Cloud account; mitcad#3295) is
never closed or opened anew for it, and never tells the user to open it
again:

- **It follows in place.** Once the sign-in is over, finished or not,
  whether it started from the form (its Sign In…) or elsewhere, the form
  shows where it sends now, the account it names, and what depends on
  the account (its title, the texts of who sees what, the choices the
  account's limits or policy open or close). A sign-in that does not
  finish gives back the form as it was, with its Sign In… again.
- **The draft stays.** What the user typed and chose (texts, choices,
  toggles, a screenshot and its crop, files added) is kept as it was. A
  choice the new account does not allow moves off, as it would for a form
  opened for that account; data that the new route does not take stays in
  the form, unsent, for a later route that takes it.
- **Nothing goes before the review.** The review the form leads to reads
  the route when it opens and names the recipient there; only the user's
  confirmation in it sends. Only Cancel, or closing the form, discards a
  draft.

## 4. Colors

The same color means the same thing everywhere. The color roles are one
table in `app/framework/Theme.hpp` (`ColorRole`; mitcad#1041): each role
has a light and a dark value, `themeColor(role, palette)` gives the
chrome's by the palette it is drawn on and `viewColor(role, dark)` the
3D view's by the view's background. The AppKit chrome reads the same
table through dynamic colors that follow the appearance
(`app/platform/macos/NativeColors.hpp`, `roleColor`). No other code
writes a color literal (see [The checks](#5-the-checks)).

1. **Status hues are reserved.** Saturated red means error, yellow
   warning, green success, and only with the level's icon or word. A
   domain palette avoids them, or differs by shape and is a recorded
   exception. Orange is the color of handles, free construction geometry
   and datums. Fully constrained construction curves keep their dashes
   and use `SketchFixed` or the active custom constrained-curve style.
   A user's own color overrides two of these defaults (mitcad#4680):
   Preferences › Display › Plane color fills origin and construction
   planes (their outline drawn from it, a middle lightness of its hue that
   reads on light and dark backgrounds), and Preferences › Sketch ›
   Construction curve color draws free construction curves, their
   previews, guide lines and the cursor's construction badge. Without one
   the roles' values (`DatumPlane` with the `DatumAxis` outline,
   `SketchConstruction`) are used unchanged; axes, points and handles
   keep their orange, and a hover or a plane pick cue over a chosen plane
   color is made readable against it (`readableHoverColor`).
2. **Recorded exceptions**: the cut / remove preview stays red (a CAD
   convention; it is a fill, the error is a dashed outline with a
   message); the X / Y / Z axes stay red / green / blue, one set for
   the view cube, the joint triad and Free Move's arrows and rings
   (mitcad#1581), which take `HandleActive` (white), not an axis' color,
   while hovered or dragged (mitcad#1707), and Measure's Δx, Δy and Δz
   lines and name tags in the view (mitcad#3551), which keep their hue
   while hovered and show the hover by a wider halo and line instead (the
   Z blue is close to the selection blue; a tag's row gets a `Hover`
   outline); the favorite star is yellow and
   told apart from a warning by its shape; the cut sheet's red and blue
   are a file convention, not UI; a drawing annotation's Color
   (mitcad#3188: red, yellow, green, …) is drafting ink the user chose
   from the model's palette (the standard DXF color indices), drawn on
   the paper and written to the files, not a status, and is always named
   in words beside its swatch; the command inputs' green and the
   components' green are categories with a legend (the panel's swatches,
   the timeline's bands); a lathe insert in Simulate's player is drawn in
   carbide gold (`CamToolInsert`, mitcad#4008), a lit solid picture of the
   insert on its holder that is never a status, told apart from a warning
   by its shape.
3. **One meaning, one role.** Selection and hover use the same role in
   the 3D view, sketch, drawings, dimension picker and Timeline.
4. **Light, dark and the view background.** Every chrome role has light
   and dark values; a role drawn in the 3D view follows the view
   background, not the widget palette. Recorded exception: the 2D sketch
   editor's filled readouts at the view's lower corner (the pointer's
   place, the view's size and the solve status badge) follow the app's
   theme, whatever the view background (mitcad#4493, app/COMMANDS.md
   "Sketch readouts in the app's theme").
5. **Contrast.** Text at least 4.5:1 against what it is drawn on,
   indicators and badges at least 3:1 (WCAG 2.2 AA).
6. **Never color alone.** Every status color comes with an icon or a
   word; category colors come with a legend.
7. **One table for both frontends.** AppKit reads the roles through
   dynamic colors that follow the appearance.
8. **Configuration rule blocks**: category colors that no status uses;
   validation and execution states are overlays (outline and badge),
   never fills; the palette's swatches are the legend
   ([configurations.md](configurations.md), "Block colors").
9. **States are opacity, not hue.** Suppressed and rolled back objects
   show at one opacity (`kStateDimOpacity`, 0.35) on both frontends.
10. **On macOS** the chrome's selection and focus follow the system's
    accent; the 3D view keeps its fixed selection blue.
11. **The accent** (`Action`, `accentColor`; the system's accent on
    macOS) is what is chosen or acts now in the chrome: the shown tab's
    filled rectangle, the primary button (one per card or dialog), the
    focus ring, a checked toggle's outline, a selected row's band in every
    list, tree and card, the Browser's markers of what is set now (the Make
    tab's dot, an isolated component's filter, mitcad#3243). Never a line or a bar for decoration, and no
    surface picks a blue of its own.
12. **Selection** in the 3D view, the sketch, the drawings, the pickers
    and the Timeline is `Select`, and what the pointer is over there is
    `Hover` (in the view and sketch mode the user's Hover color,
    mitcad#3270, whose default is `Hover`). The timeline's marker is
    `TimelineMarker`, not the accent.
    In a command, the 3D view's hover takes the active selection input's
    color (its `Input1` to `Input4`, lighter), so that the hover shows
    which input a click fills; where that color is under 3:1 against the
    hovered object's resting color (rule 5), the view's `Hover` is used
    instead, and where `Hover` too is under 3:1 against it, `Hover` made
    darker on a light object or lighter on a dark one, just far enough to
    reach 3:1 (`readableHoverColor`, mitcad#3180). The case: the datums'
    and construction curves' orange under the second input's orange
    (Sweep's Path over a Helix Curve, Revolve's Axis over a construction
    axis), about 1:1, and `Hover`'s blue on that orange, about 1.5:1.
    Applies to the construction planes, axes, points and curves and the
    sketch curves in the view.
    **The geometric constraints' picks are the exception** (mitcad#3648,
    GitHub mitcad/Mitcad#1243): what Tangent, Parallel and the other
    geometric constraints have accepted (clicked, or carried in from the
    selection) is the geometry they take, as a selection is, so it is
    painted in the user's Selection color (`selectionColor()`, `Select`
    by default), in the curve's own line type and the highlight's width,
    and the pick still to come under the pointer in the Hover color; the
    other command inputs keep their own colors: Sketch Dimension's and the
    2-Tangent and 3-Tangent Circle's references `SketchPicked`, the trim
    and repair previews theirs. Not `SketchPicked`'s green, which an
    unhighlighted curve's Constrained curve color could match, so a pick
    read as "fully constrained".
    **A window selection's box while it is dragged** (mitcad#3651,
    mitcad#5419) has one look in the 3D view, sketch mode and on the
    drawing sheet (`app/view/WindowBoxLook.hpp`): a 1 px line (times the
    device pixel ratio where the drawing takes device pixels) over a fill
    of the same color at alpha 30, solid while the pointer is right of the
    press point (a window: what lies inside) and dashed while it is left
    of it (a crossing: also what it crosses), switching as the pointer
    passes the press point. The line type tells the two apart (rule 6),
    not a hue: both are the selection's color (the 3D view's the user's
    Selection color, `selectionColor()`; the drawing sheet's `Select`), no
    red or green fill (rule 1).
13. **Support**: the Boost development pill's outline and rocket only;
    its label is `Text`, and it fills with a translucent tint only under
    the pointer. **DiscordFill** and **DiscordMark**: the Discord pill
    only (mitcad#2159), Discord's own blurple under its logo mark and ×
    in white; a brand color, not the accent, used nowhere else.
14. **Design tags** (mitcad#3634, GitHub mitcad/Mitcad#1232): each open
    design takes the first of `DesignTag0`–`DesignTag7` no other open
    design has (cycling when more than eight are open), shown as a dot on
    its document tab and on the title row of the floated Browser, Command
    panel and Timeline, beside the design's name so ownership reads
    without the color. The system title bar shows the panel's own name
    (mitcad#4502).
    The name follows the design's at once, as the tab's does (Save As, a
    rename in the Projects panel, mitcad#4330).
    The chosen tab keeps its accent block and the dot gets a ring in
    `AccentText` there; focus keeps its own ring. Tab Color in the tab's
    menu sets another tag by its name (Teal, Orange, …), Other Color… any
    color, Automatic the design's own again. A category color with its
    name, not a status.
15. **Card material**: `cardFillColor` and a hairline of
    `cardBorderColor` for every card and bar, `cardShadowColor` for its
    shadow. **Lines**: the separators between groups and under the tab
    row are `windowColors(…).line` or `cardBorderColor`, one pixel (a
    hairline on a high-density screen).

### The role table

Light / dark values; a 3D view role's "dark" value is for a dark view
background. AppKit: what `roleColor` gives where it is not the table's
dynamic value.

| Family | Role | Light / dark | Meaning | AppKit |
|---|---|---|---|---|
| Status | `ErrorText` | #b00020 / #ff9c9c | an error's text and icon | systemRed |
| | `ErrorBorder` | #d02020 / #ff5a5a | an error's ring, outline, underline | systemRed |
| | `ErrorFill` | #fbe3e3 / #4a2025 | the box behind an error, under the window text | |
| | `ErrorBadge`, `BadgeMark` | #d32f2f, white | the error badge and its "!" (also the information and success badges' mark) | systemRed |
| | `WarningText` | #8a5a00 / #e6b450 | a warning's text: the darkest yellow that reads on a light window | |
| | `WarningBorder` | #a87d00 / #f2c230 | a warning's ring and outline (geometry outside the build volume) | |
| | `WarningFill` | #fff1c8 / #4a3a14 | the box behind a warning | |
| | `WarningBadge`, `WarningMark` | #f5c400, #2a2000 | the yellow triangle and its dark "!" | systemYellow |
| | `SuccessText`, `SuccessBadge` | #16702f / #6ccf86, #1a7f37 | a check the user asked for that passed | systemGreen (badge) |
| | `InfoText`, `InfoBadge` | #4c525c / #b4b8be, #1a6ee0 | information, hints, progress; an import note's badge | secondaryLabel, systemBlue |
| Interaction | `Action` | #1a6ee0 / #5aa2ff | the chrome's accent where the system gives none | controlAccent |
| | `Select` | #1f7aff | selection in the 3D view, sketch, drawings, pickers. Preferences › Display › Selection color overrides it in the view and sketch mode (`selectionColor()`); Selected face color (mitcad#4295) the fill of selected faces and bodies outside a command, their outlines keeping Selection color (`selectedFaceColor()`) | |
| | `SelectLine` | #1f7aff / #66b2ff | a feature's input lines in the view | |
| | `Hover` | #e040e0 | what the pointer is over: view, sketch, drawings, dimension picker, Browser and timeline hover. Magenta since mitcad#3270 (the earlier blue #2f9bff was 7° of hue from an unconstrained sketch curve's): at least 75° of hue from `Select`, `SelectLine`, `SketchFree` and `SketchPreview`, no status hue, at least 2.6:1 on every view background preset (unit test `color_roles`). Preferences › Display › Hover color overrides it in the view and sketch mode outside a command (`hoverColor()`); a command's inputs keep their own colors under the pointer | |
| | `HoverFill` | #e9f1fc / #343c48 | a hovered row or cell | |
| | `SearchMatch` | #00838f / #4dd0e1 | a search's match (teal, no status hue) | |
| | `DropAllowed`, `DropRefused` | success's green, the error's ring | where a dragged item would go | |
| Neutral | `Window`, `Surface`, `Raised`, `Text`, `TextSecondary`, `TextHidden`, `TitleText`, `Line`, `AccentText` | the chrome's tokens (`WindowColors`) | Docked and Floating | label, secondaryLabel, separator |
| | `TimelineMarker`, `GroupBand`, `ViewInk` | | the timeline marker, an open group's band, the ink in the boxes over the view | |
| | `PopupBorder` | #7c828b / #707580 | the 1 px frame of every popup (drop-down lists, menus, completers) under Qt's portable style, at least 3:1 on the chrome's surfaces (mitcad#2081) | |
| States | `BoundText`, `BoundFill` | #174ea6 / #d6e4ff on #dce8fb / #1e3a66 | a value bound to a formula or a configuration: one fx style | |
| Command feedback | `Input1`–`Input8` | #1f7aff, #ff8c00, #2ca02c, #9b30ff, #007c83 / #3eb9bf, #886345 / #c7996e, #ae3a77 / #ea86ac, #443c94 / #9b95e7 | the command panel's selection inputs, one table for Qt and AppKit | |
| | `PreviewAdd`, `PreviewRemove` | blue, red | material added; material a cut removes (red: recorded exception) | |
| | `PreviewFailed`, `Interference` | the error's ring | a failed feature's dashed outline; overlapping volume, drawn over the bodies that contain it, a fifth see-through with its boundary in the role (mitcad#5423); a Minimum Distance's line closer than its clearance (mitcad#2519) | |
| | `PreviewTarget`, `ExtendedTool` | #00a6b4, #ff8c00 | what an inspection points at (a Minimum Distance's line between the closest points, mitcad#2519); a split's tool | |
| | `Handle` | #e07b1a | manipulators, the timeline marker's handle, snaps, drawing picks; the 2.5 px frame around a sketch constraint's symbol for 500 ms after a snap's point alignment added it (mitcad#4282) | |
| | `Provisional`, `FeatureFaces` | orange, amber | a mesh being made; a selected Fillet's own faces | |
| | `HandleActive` | #ffffff | an axis-colored handle (Free Move's arrows and rings) hovered or dragged, white over its dark halo: none of the axis colors, no status hue, not the selection's blue that the Z axis' is close to (mitcad#1707); other handles take `Select` | |
| View | `Body`, `Edge`, `HiddenEdge`, `Thread`, `BuildVolume`, `PrintBed`, `SectionCap`, `DatumPlane`, `DatumAxis`, `ProfileFill` | | the view's own objects; Simulate's machine parts (a lathe's sub-spindle, mitcad#2405; its zones and its turret's body, mitcad#2412) as thin lines in `Edge`, apart from the tool's `Handle`; lines drawn on a body that are not its edges (cosmetic threads, a flat sheet's punched forms, mitcad#3265) in `Thread`. `Edge` is the default of Preferences › Display › Body edge color (mitcad#3839), which overrides it, with Body edge width, for the bodies' plain edges in the modeling view (the user's own color, not a role); under an edited sketch the bodies keep `Edge` and one device pixel. A datum drawn over the bodies (mitcad#4299: the origin planes while Create Sketch waits for a plane) keeps its own look, `DatumPlane` see-through at its usual transparency (0.75) with its `DatumAxis` outline, so that the bodies read through it and it reads as the same plane; its hover and the plane pick cue are drawn over the bodies with it, in the hover's color. `ProfileFill` is the default of Preferences › Sketch › Profile fill (mitcad#4496), which overrides it, with its Opacity (0 to 60 %, 40 % by default), for every sketch's regions in the view, the edited sketch's and the finished sketches' (the user's own color, not a role); a region outside the active component stays paler in proportion, a region without fill stays without, and the hover over a region keeps its outline in the hover's color with a fill no more opaque than the regions' | |
| | `HiddenEdgeSolid` | #5f58a8 / #9f95ea | the edges behind faces drawn as a Solid Line (mitcad#3313, Preferences › Display › Hidden edge style): a muted indigo, a hint of the body's blue-grey `Edge` yet apart from it in hue and from the selection's blue; at least 3:1 on the body's faces and on every view background preset of its tone (`app.unit`'s color roles test). Its light value wherever Shaded with Hidden Edges draws it, over the body's light faces whatever the background; its dark value only on the dark paper of Wireframe with Hidden Edges. The dashed styles keep `HiddenEdge`, whose one grey-blue reads only 1.2:1 to 2:1 on the light backgrounds | |
| | `HoverHiddenEdge` | #4436a0 | the edges behind the faces of the body Shaded with Hidden Edges on Hover reveals under the pointer (mitcad#5425): `HiddenEdgeSolid`'s indigo, deeper, solid lines; at least 3:1 on the body's faces (about 6.9:1) and on the hovered face's tint (the body's face under the Hover color at the hover's 50 %: about 4.0:1 with the default Hover color, 6.7:1 with a light one), where `HiddenEdgeSolid` read 2.7:1; apart from `Edge` (the edges in sight, or the user's Body edge color) in hue and saturation and from the selection's blue (`app.unit`'s hover hidden edge test). One value on both backgrounds: the lines always lie on the body's light faces | |
| Domain | `DesignTag0`–`DesignTag7` | #158993 / #19a4b0, #c16310 / #e77613, #7a33cc / #ad81df, #198d66 / #1ea97b, #d22da1 / #df6abc, #3939c6 / #8c8cde, #b56a4a / #c3866c, #b339c6 / #ca75d7 | the open designs' tag colors (mitcad#3634, GitHub mitcad/Mitcad#1232; `framework/DesignTags.hpp`): teal, orange, violet, sea green, magenta, indigo, brown, orchid, in the order designs take them; a dot on the design's document tab and on its floating panels beside the design's name, never alone. Off the status hues and the accent's blue, at least 3:1 on the chrome's surfaces (`app.unit`'s color roles test); on the chosen tab's accent block the dot has a ring in `AccentText`. Tab Color in the tab's menu chooses another by its name, or any color | |
| Sketch | `SketchFree`, `SketchFixed`, `SketchCenterline`, `SketchConstruction`, `SketchProjected`, `SketchInactive`, `SketchDriven`, `SketchDimension`, `SketchAxis`, `SketchPicked`, `SketchPreview`, `SketchGuide`, `SketchTrim`, `SketchHalo` | one value for the view and the overlay, by the background | the sketch's states | |
| Domain | `Component0`–`Component7` | #e0892a, #3aa35b, #8e5bd0, #2aa7a7, #5560c8, #8d6e63, #c45a9a, #3d8bd9 | the components: timeline bands, section caps, Component Colors (no red, no olive); the Default component palette. Preferences › Display › Component colors offers pre-made palettes beside it (Deuteranopia, Protanopia, Tritanopia, Monochrome; `ComponentPalette`, their values in `Theme.cpp`), Custom (mitcad#3134) and None (mitcad#4122: no component colors in the Browser and the timeline, Default's in the 3D view): each pre-made color has a light-surface and a dark-surface value of one hue, at least 3:1 on its theme's surfaces, off the status hues and olive, the eight told apart under the palette's deficiency (unit test `component_palettes`); the chrome takes its palette's value, the 3D view its background's | |
| | `AxisX`, `AxisY`, `AxisZ` | #e84f4f, #4cb05e, #3f8cff | the axes: view cube, joint triad, Free Move's arrows and rings (mitcad#1581), the CAM setups' work zero arrows (mitcad#2762) | |
| | `JointA`, `JointB`, `JointOrigin` | #f28c28, #2ab57d, #17a2b8 | a joint's sides and motion origin | |
| | `PrintOverhang`, `PrintThin`, `PrintGap` | #7e3fd0 / #b48cff, #c2188b / #ff6ec7, #00897b / #4dd0c0 | Print Analysis' categories (violet, magenta, teal: narrow gaps, mitcad#1519), by the view's background, with the legend; `PrintThin` also Minimum Radius' marker and its faces under the limit (mitcad#2518: the place that is too tight, as a thin wall is) | |
| | `RuleFrame` … `RuleAction`, `RuleText` | see [configurations.md](configurations.md) | the rule blocks' categories under white text | |
| | `CamStock`, `CamLeftThin`, `CamLeftThick`, `CamGouge` | #b0aaa2 / #8c877f, #4fb3bf / #6fd0db, #5e35b1 / #9575cd, #b3123a / #d62d55 | Simulate's stock (mitcad#1013): the stock grey (nothing left over the part reads as the stock), the material left from teal (thin) to violet (thick), a cut into the part deep crimson (red is always trouble, mitcad#4262; kept 12° from the error badge's red); by the view's background, with the legend in the Simulate window. `CamStock` is also the uncut stock of the setups shown (mitcad#2552): see-through (transparency 0.75) so the part reads inside it, its outline in thin solid `CamStockEdge` lines, never over the toolpaths | |
| | `CamCompareLeft`, `CamCompareOver`, `CamCompareGouge`, `CamCompareNotJudged` | #26a69a / #4db6ac, #7fb3e0 / #6a9fcc, #b3123a / #d62d55, #ececec / #5a5a5a | Simulate's stock compared with the part (mitcad#4262, the player's Display ▸ Stock Color ▸ Comparison): more than the leftover stock left teal (still to cut; at least 30° in hue from the success's green, so that nothing left to cut reads as done, and from the over-cut's blue), within its tolerance the stock's own material color (a good part reads as plain metal), more removed than the leftover light blue, cut into the part deep crimson (the alarming one), not judged (under an overhang) a pale gray; teal and crimson differ in lightness too, for color-blind eyes; by the view's background, with the legend in the player (`app.unit`'s color roles test) | |
| | `CamStockAluminium`, `CamStockSteel`, `CamStockStainless`, `CamStockPlastic`, `CamStockWood`, `CamStockBrass`, `CamStockCopper` | #c9ccd0 / #b4b8bd, #8e9297 / #7d8186, #a9afb6 / #979ea6, #e8e6e1 / #d6d3cc, #c8a47a / #b08d64, #c2ad80 / #ad9a72, #c07a52 / #a86846 | Simulate's stock in the setup's Stock Material (mitcad#4262; aluminum when none is set): metals lit bright and sharp in their highlights, plastic softer, wood matte | |
| | `CamStockEdge` | #5c5650 / #c8c2b9 | the uncut stock's outline (mitcad#2569): the stock's own warm grey, darker on a light background and lighter on a dark one, at least 3:1 on every view background preset and over two of the stock's see-through faces (`app.unit`'s color roles test); apart in hue from the body's blue-grey edges. `HiddenEdge`'s one grey-blue on both backgrounds read only 1.2:1 to 2:1 on the light ones | |
| | `CamToolShank`, `CamToolHolder`, `CamToolSpindle`, `CamToolInsert` | #b4bac2, #7d8590, #5f6670, #d4a017 | Simulate's tool drawn as lit solids in the simulation player (mitcad#4008, `view/CamToolSolidOverlay.cpp`): the flutes in the handles' orange (`Handle`), the shank a light steel grey, the holder a darker steel, the spindle nose darker still (each apart from the next, so that the stick-out and the gauge line read), a lathe insert carbide gold. One value on either background: lit solids, not lines. The steels are grey enough to read as no status; the insert's gold is a recorded exception (rule 2), the insert's picture told apart from a warning by its shape | |
| | `CamTable`, `CamTableHole` | #9aa0a6, #2b2e32 | the machine's table drawn under the stock in the simulation player (FX1, `view/CamTableOverlay.cpp`): a cast iron grey, its holes' rings near black on it; one value on either background, as the tool's lit solids | |
| | `CamFixture` | #8fabc8 | a setup's fixtures (a vise, clamps, a plate) in the simulation player (FX2, `view/CamTableOverlay.cpp`): a blued steel, apart from the table's grey and the stock materials' colors; one value on either background, see-through on demand | |
| | `DraftPositive`, `DraftUnder`, `DraftNegative` | #2b8cbe / #74c0e8, #c2185b / #ec6aa0, #7b5cc4 / #b59cf0 | Draft Analysis' classes (mitcad#2166): blue where a face has the draft towards the pull, raspberry where it needs more draft, violet where it has the draft only against the pull (the other mold half); by the view's background, with the legend; none of the status hues, each far in hue from the others. Also Accessibility Analysis' classes (mitcad#2638): blue where a tool reaches a face, violet where it reaches it in part, raspberry where it does not (the face that needs attention, as the draft that is too little) | |
| | `DeviationInside`, `DeviationNeutral`, `DeviationOutside` | #2166ac / #6baed6, #a0a0a0 / #bdbdbd, #c51b7d / #e77fc0 | Point Cloud Deviation's diverging scale (mitcad#2240): a measured point blue inside the material, grey within the tolerance of the faces, magenta outside, shading from the grey at the tolerance to the full colour at the scale's limit; by the view's background, with the legend; none of the status hues, the two ends far apart in hue | |
| | `DeviationUnmeasured` | #cfcfcf / #6e6e6e | the points of the cloud a shown Point Cloud Deviation did not measure (mitcad#2265: outside its sample, or failed): a grey between `DeviationNeutral` and the view's background, so the whole cloud stays in sight without reading as within tolerance; the legend's entry says how many were measured | |
| | `ZebraDark`, `ZebraLight`, `CurvatureConcave`, `CurvatureFlat`, `CurvatureConvex`, `Isocurve`, `EnvironmentSky`, `EnvironmentFloor`, `EnvironmentLight` | #1d2126, #f3f5f8, #3366b3, #b0b4ba, #c2408f, #1b2a4a, #c9d8ea, #3a3f46, #ffffff | the surface quality analyses (mitcad#2517): a Zebra's near black and near white stripes; a Curvature Map's diverging scale, blue where a face is hollow (or a saddle), grey where it is flat, magenta where it bulges (or is a dome), shading from the grey at zero to the full color at the scale's limit, the ends far apart in hue and none of the status hues; an Isocurve Analysis' curves in a dark blue over the faces; the Environment Map's studio picture (a pale sky, a dark floor, white lights). The same on either background: the colors are baked into the drawn vertices and the picture; with the legend | |
| | `ThicknessLow`, `ThicknessMiddle`, `ThicknessHigh`, `ThicknessOver` | #74d3b0, #3f8fd2, #2e2a8c, #e8740c | Thickness Analysis (mitcad#2639): a sequential scale darkening from a light teal (the thinnest wall of the scale) through blue to indigo (the thickest), and orange for the walls over the maximum; the walls under the minimum keep `PrintThin`'s magenta (a wall too thin, as Print Analysis marks it), drawn over the scale. None of the status hues, the orange at least 60° in hue from the scale and from the magenta. The same on either background (baked into the drawn vertices); with the legend, whose scale entries give the walls in mm | |
| | `SymmetrySymmetric`, `SymmetryAsymmetric`, `SymmetryUnique` | #128c7e / #4ccbbd, #7b4fd0 / #b398f2, #ad1457 / #f06292 | Symmetry Check's classes (mitcad#3867): teal where a face's mirror image lies on the same body everywhere (symmetric), violet where it does in part (asymmetric), raspberry where it does nowhere (unique, the face that needs attention); by the view's background, lighter on a dark one, with the legend that names the classes and the pointer's tooltip that names a face's class (the color is never the only cue). None of the status hues, the teal at least 30° in hue from the success's green, each class at least 60° in hue from the others (`app.unit`'s color roles test) | |
| Chrome | `Support` | #d81b60 / #f06292 | the top bar's Boost development pill (mitcad#1990): its outline and rocket (an indicator, at least 3:1 on the windows), its label in the window's text (`Text`); it fills only under the pointer, with a translucent tint of the pink (20%, pressed 32%) that keeps the label's contrast. A quiet, warm call to support the project that does not draw the eye, apart from the error's red and the accent's blue | |
| | `DiscordFill`, `DiscordMark` | #5865f2 (both themes), #ffffff | the top bar's Discord pill (mitcad#2159): Discord's blurple fill (a badge under its mark, 4.6:1; a shade darker under the pointer and pressed) and its logo mark and × in white, as Discord's brand guidelines give them | |
| Formula | `FormulaName`, `FormulaFunction`, `FormulaKeyword`, `FormulaNumber`, `FormulaUnit`, `FormulaOperator`, `FormulaString` | #0a559f / #86bdff, #6238b5 / #c9b1ff, #961e74 / #f59ad9, #00636c / #4fd1d9, #87420e / #f2a96a, #505664 / #b0b6c0, #505d00 / #c8d46a | the Formula Editor's text by its tokens' kinds (mitcad#2179): names, functions, `LET` and the constants (bold), numbers, units, operators and brackets, quoted texts; texts at least 4.5:1 on the fields and on the two fills below, none of them a status hue. An unknown name is `ErrorText` with the `ErrorBorder` wavy underline (a word or mark beside the color) | |
| | `FormulaLine`, `FormulaBracket` | #dde3ec / #23272e, #d3e2f7 / #2b3b55 | the line with the caret and the bracket at the caret with its match, fills under the text | |
| Domain | `ContinuityNone`, `ContinuityG0`, `ContinuityG1`, `ContinuityG2` | #b5179e / #e27ad3, #7b4fd0 / #b398f2, #2166ac / #6b9be0, #00897b / #4dd0c0 | Continuity Analysis' classes (mitcad#2521): an edge drawn magenta where its faces do not touch, violet where they touch (G0), blue where they are tangent (G1), teal where they are curvature continuous (G2); by the view's background, with the legend in the panel; none of the status hues, each at least 30° in hue from the next | |
| Command feedback | `PreviewPiece`, `PreviewPart` | #2f4fa8, #c04fd0 | a preview's pieces and the parts that join them (mitcad#2691, `CommandDef::previewTone`): every other piece in a dark blue, at least 0.25 in lightness from the preview's light blue and nearly opaque (transparency 0.2, the pins 0.3, the blue 0.5) so that it holds over a light background (a violet of the same lightness read as the same blue once see-through), so that pieces side by side differ, and the pins in a deep magenta at least 40° in hue from both (`app.unit`'s color roles test); none of the status hues, apart from the handles' orange and the cut's red | |
| Neutral | `FieldBorder` | #6b717a / #80858f | the 1 px frame of a text field, a spin box and a text edit, the 1 px ring of a check box and the 1.5 px ring of a radio button (a 1 px antialiased circle covers no pixel whole) under Qt's portable style (mitcad#2727, `IconSizeStyle`), at least 3:1 on the field's fill and the chrome's surfaces; the style's own outline (the window's colour darkened) read 1.1:1 on a dark window. A focused field keeps the style's focus ring, an indicator the keyboard moved to takes the accent | |
| Neutral | `TextHiddenDocked` | #636870 / #9398a0 | a hidden Browser row's name in the Docked layout (mitcad#4676, GitHub mitcad/Mitcad#1612): the lightest (light) and dimmest (dark) of `TextHidden`'s blue grey that keep 4.5:1 on the window, the panels, the raised controls (white too on a light theme) and the Rows background's box under the pointer's 8% tint; about 2.9:1 (light) and 2.4:1 (dark) apart from `Text`, where `TextHidden` is 2.1:1 and 1.2:1. Not on a Floating card (its see-through material keeps `TextHidden`), on the active component's tint (a hidden header there keeps `TextHidden`, which reads on every component colour's tint) nor on the selection's band (a selected hidden row keeps `TextHidden`, which keeps 4.5:1 there, mitcad#4723) | the table's value (the native rows' "dimmed" tone) |

The table's order is the enum's; `allColorRoles`, `colorRoleName`,
`colorRoleUse` and `colorRolePartner` list it for the checks. A new role
goes at the end of the enum, before its end marker `ColorRole::Count`
(not a role), and its row at the end of the table; the color roles test
compares the table's length with the marker.

**A region without fill** (mitcad#2194): Show profiles fills a sketch's
regions with `ProfileFill`, but a region outside the sketch's outline
set (a hole's disc in a plate) has no fill at all, only its outline in
the sketch's color, so that it reads as the hole it is. Not a paler
`ProfileFill`, which would read as material that is merely inactive.
The pointer over it and its selection fill it in the hover's and the
selection's own styles, as any region's, so it is still found and
picked. A sketch whose closed curves cross has no outline set: all its
regions are filled. The same in sketch mode and for the sketches shown
in the design, in the Docked and the Floating layout.

**The plane Create Sketch would take** (mitcad#3231): `Hover`, not a
role of its own. A plane is large and pale, and a hovered face's tint
over it did not tell it from the other planes, so the plane under the
pointer is filled more strongly (transparency 0.35) with an outline twice
a highlighted face's, as the plane is drawn (its size on the screen too)
and behind the bodies in front of it. Only what a click takes is marked:
a face in front that takes the sketch gets the face's hover instead, and
a plane behind a face that cannot take it is not marked at all. The
same in the Docked and the Floating layout.

**A hover of something hidden** (mitcad#5486; the Browser row's hover of
a body or component, mitcad#1022, and the timeline's hover of a step's
faces, mitcad#1041): `Hover`, in two looks of one meaning. Where its
faces are in sight they get the hover's tint (half the hover color over
the face) at their own depth, so they are hidden exactly where another
body's face is in front of them, at every zoom and in every visual style
that draws faces or edges. Where other bodies hide them they show
through as an x-ray: the faces at a quarter of the hover color, without
depth, and their outline (the face boundaries, at the highlight's
boundary width) opaque in the hover color. So a hover answers "where is
it?" also for a body hidden behind or inside others, and the hidden part
never reads as one in sight: the x-ray is fainter than the tint in sight
(two hidden faces over one another, both sides of a thin stiffener behind
a plate, reach about 0.44 of the way to the hover color, the tint in
sight at least 0.5) and keeps its opaque outline, which a face in sight
does not have through the bodies in front of it. The same in the four
edge styles (Shaded with Visible Edges Only, Shaded with Hidden Edges,
Wireframe with Visible Edges Only, Wireframe with Hidden Edges), in the
Docked and the Floating layout. A selection's faint copy through the
bodies is the selection's (View › Selection Through Bodies), not a hover.

**A pick's marker** (mitcad#3467, Blend Curve's ends; `CommandDef::pickMarkers`
and `hoverMarker`): the command inputs' colors, not a role of their own.
The point a pick chooses (the end of Curve 1 or Curve 2 a Blend Curve
joins) is a dot filled with its input's swatch color (`Input1` …, as the
panel shows it beside the input) inside a white ring over the handles'
dark halo, so that the dot reads on a light and a dark view background and
over the curve whatever the input's color, with its label (*End 1*, *End
2*) in the ink of the boxes over the view on their near-white box and a
strip of the input's color at the box's left as its legend: the label and
the shape carry the meaning without the color. What a click on the item
under the pointer would choose is the same point as a hollow, dashed ring
round a small dot in the input's hover color (its color lighter, as the
view's hover in a command, rule 12), with the hover's fallback where that
is under 3:1 against the view's background: `Hover`, then `Hover` darker
or lighter (`readableHoverColor`). Only the commands that ask for it; the
preview's other markers keep their orange cross. The same in the Docked
and the Floating layout. A marker with a way it points (mitcad#4350: a
joint origin's Z axis under the pointer in Joint, As-Built Joint and Joint
Origin) adds a short arrow of the same color from the ring's edge, over the
handles' dark halo; seen end-on, the ring alone. Its label is then a
caption that says what the point is (*Circle center*, *Face center*,
sentence case), on the same near-white box with the strip of the input's
color, beside the ring on the side away from the arrow so that it never
covers it.

The command panel assigns **selection swatches** in palette order to the
flat fields shown for the current inputs (mitcad#5679). A click-only field keeps the next flat field's swatch
without advancing that order. Each list row takes the first swatch free of
flat fields and earlier rows of any list. On exhaustion, a list cycles
through its own swatches. A list that has yet to receive a swatch uses the
first one free of flat fields, or a neutral swatch if the flat fields
use the whole palette. A field's explicit `InputDef::color` takes precedence. The
form and the view use the same swatch, with the appropriate variant of
`Input5`–`Input8` for the view's background.

**A selection field's picks under the pointer** (mitcad#4636, GitHub
mitcad/Mitcad#1520; `CommandSession::hoverField`): the command inputs'
colors, not a role of their own. An item picked in two inputs is drawn
once, in the first input's swatch color (mitcad#656); while the pointer is
over an input's selection button, its picks (`InputDef::hoverPicks`: a
chain's row, its whole chain) are drawn in that input's swatch color over
the others, the same look as its picks otherwise (no hover tint), and
leaving the button draws them as before. The button itself and its
swatch keep their look: the view, not the panel, shows the answer. A
row of the pick list (mitcad#2064) keeps the view's hover color over it.
The same in the Docked and the Floating layout and the native form.

**A selection input's list of picks** (mitcad#2064, the target bodies'
list of mitcad#3545): the ▸ beside the chip opens the list under the row,
▾ closes it. Every command panel opens with its lists closed, a feature
edited again and a panel after a restart too, so that a panel keeps its
size; the open state belongs to that panel alone (opening a list leaves
every other panel's as it was) and is not remembered in the settings
(mitcad#4783). A list with a gone pick opens by itself (mitcad#1780).

**The point a click takes on dense geometry** (mitcad#3544, GitHub
mitcad/Mitcad#1191; Move/Copy's Origin Point and Target Point,
`InputDef::pickCloseUp`): the command inputs' hover color, not a role of
its own, as the provisional marker above: a hollow ring of eight dashes
round a small dot, centered on the exact point, in the input's color
lighter with the same fallback to `Hover` (`readableHoverColor`, at least
3:1 against the view's background), each stroke over a dashed halo of
`ViewInk`, so that it reads on a light and a dark view and over the edges
it lies on. It stays compact (a ring of 9 px) and open: its gaps and
middle leave the neighbouring points visible, so it does not grow with
the points around it; the extra separation is the close-up's. The
**close-up** beside the pick list is a picture of the scene twice as
large at the same camera (lines and markers at their own widths), framed
in `Line` as the list beside it, with each point the list offers as a
small ring of the same color over the halo and the point under the
pointer (a row's or a mark's) with the cue. It goes beside the list,
never over the list or the pressed area, clear of the cards where it can
be, and not at all where the view has no room. The same in the Docked and
the Floating layout.

**A milling toolpath's moves** (mitcad#1013, mitcad#3017): roles of the
view, not roles of their own, none of them a status hue: rapids dashed
in `HiddenEdge`, cuts in `PreviewTarget`, moves going straight down
(plunges) in `Input2`'s orange, moves going down along the way (ramps,
helices, a ramp down the contour) in `Input4`'s violet, so that a ramp
reads apart from both a cut and a plunge; the current operation in
`SelectLine`, one out of date dotted in `HiddenEdge`. A lathe's
toolpaths draw every move going down as a plunge.

**A curvature comb** (mitcad#2520): what an inspection points at, so
`PreviewTarget` (by the view's background), not a role of its own: the
teeth thin, the line through their tips heavier, and an inflection point
a ring of the same colour filled with the sketch's halo (the
background's tone), so that it reads over the curve and the teeth without
a status hue. Inspect › Curvature Comb draws the same lines as the
inspection's shape, with each inflection a labelled marker. In sketch
mode it is drawn under the selection's highlights, so that a selected
curve stays in the selection's colour.

**A trim's kept side** (mitcad#2733): a command that trims a body to a
plane or a tool and whose preview is its result (Sheet Cut's To Plane)
shows the trimmed body and no marker of the side kept: what remains is
the marker, and Flip swaps it in the preview. Where only one side can be
kept (a face's bend lies on the other), the other side is refused with
its reason in the panel's message, not drawn. A command that previews
its tool instead shows the material it takes away in `PreviewRemove`
(red), as a cut does.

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
([app/COMMANDS.md](../app/COMMANDS.md), "The high-contrast pointer").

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
([app/COMMANDS.md](../app/COMMANDS.md), "The sketch editor's idle pen").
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
([app/COMMANDS.md](../app/COMMANDS.md), "Sketch pen pointer" and "Sketch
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
([app/COMMANDS.md](../app/COMMANDS.md), "Construction (X) at the sketch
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

## 5. The checks

The ctest `repo.ui-strings` (`tools/ui-strings-check`) reads the
user-facing strings of `app/` (the literals of `tr()`, `QT_TR_NOOP`,
`translate` and `QT_TRANSLATE_NOOP`, and the AppKit `@"…"` strings other
than identifiers), the string literals of the Rust sources in `core/`
(tests, `src/bin` tools and each item a `#[cfg(test)]` guards left out:
a test module, a test helper, a field; the scan goes on after it) and the prose
of the user-facing documents (`docs/user-guide.md`, `README.md`), and
fails on:

- "..." where "…" belongs;
- *Mitcad* as the program's name (identifiers in backticks and the
  stored names above are not text);
- " > " as a menu path separator;
- the retired terms of this page (*Library Parts*, *Part Picker*,
  *Linear Part*, *Derived Part*, *Parts List*, *History marker*,
  *Fully defined*, *over-constrained*, *datum plane*, *Floating chrome*,
  *Search Commands*, *Change Parameters*, *Save As DXF*, *ribbon*) and
  British spellings (*colour*, *centre*, *metre*, *licence*, *cancelled*,
  *modelling*, *favourite*, *mitre*, *grey*, *behaviour*, …), as whole
  words in any case;
- a short word capitalised inside Title Case (*Save As Mesh*, rule 1);
- "deg" after a number (rule 7), and in the app's texts " x " between
  numbers or placeholders (`%1 x %2 mm`, rule 7);
- an AppKit `@"…"` literal that reads as text (words with a space, or a
  capitalised word) and is not a system menu item or a title the code
  compares with, nor an error the Quick Look extension gives Quick Look
  (shown as the file's icon, from a process without Qt) (`kObjcAllowed`,
  rule 10): AppKit texts go through
  `QObject::tr`;
- a value quoted as `'{x}'` in a Rust string (rule 6);
- `SelectionItem::logDescription()` (an item's internal name and its
  owner's id, for logs) inside the arguments of a `tr()` text and its
  `.arg()` chain or of a text setter (`setText`, `setToolTip`,
  `showStatus`, `showError`, …; mitcad#1741, "What a text says");
- in the app's texts, a count put in with `.arg()` before a bracketed
  plural, `%1 face(s)` or `%2 thin region(s)` (up to two words between,
  none of them a short word; rule 12, mitcad#1758): the count is `%n`.

The commands' developer document (`app/COMMANDS.md` and its
continuations `app/COMMANDS-2.md` and `app/COMMANDS-3.md`) is read for the British spellings only (`--spelling`, mitcad#1478): it names code, log
lines and keys that the other rules would read as UI texts. Its code
spans may go on over the lines of a paragraph, a list item or a table
row; a line that would start a list item (`+ 5 mm`) or a heading ends
the paragraph there, as Markdown reads it.

`repo.ui-strings-self-test` checks the scan on planted text. A string
that must keep a retired word (a quoted stored id, a file format's own
term, a string of Qt's own translation context) goes into the check's
allow-list (`kAllowed` in `check-ui-strings.cpp`) with its reason; a Rust
string whose quotes belong to a syntax goes into `kRustAllowed`. Texts
built at run time and `QStringLiteral` labels are not seen, nor is
sentence case against Title Case or which values a message quotes; a
reviewer checks those against this page.

The colors (mitcad#1041):

- The ctest `repo.ui-colors` (`tools/ui-colors-check`) reads the sources
  of `app/` (comments left out) and fails on a color literal outside the
  role table (`app/framework/Theme.cpp`): a hex color in a string
  (`"color: #1f7aff"`), a style sheet's `rgb()` / `rgba()` of literal
  channels or color name (`"color: white"`), a `QColor` of literal channels,
  `QColor::fromRgb` or `fromHsv` of literal channels, `qRgb`, an OCCT
  `Quantity_Color` of literal channels or an OCCT color name
  (`Quantity_NOC_WHITE`), or an AppKit color of a literal red or white
  (`colorWithWhite:`); in the icons' color table (`app/framework/Icons.cpp`) every
  six-digit hex integer too. The icons' error, success and warning
  source colors are drawn in their roles (`iconStatusRole`: the error's
  red, the success's green, the warning's yellow). A file may hold as many as its entry in the check's allow-list
  (`kAllowed` in `check-ui-colors.cpp`) says, with the reason: the
  rendered view's lights, the exported web page's style sheet, the view
  background presets, the annotation inks, the orientation cube's
  artwork, the sketch point markers' outlines, the favorite star, … A new
  color is a role, or a recorded exception with its reason.
  `repo.ui-colors-self-test` checks the scan on planted sources.
- The unit test `app.unit` (`app/tests/color_roles.cpp`) reads the role
  table: every text role at least 4.5:1 and every indicator 3:1 on the
  light and the dark chrome's window, panel and raised surfaces (the
  status texts also on the Floating card; a hidden Browser row's name,
  `TextHidden` #4c525c / #d0d4da, also on every Floating row card, the
  window's colour at 80% or 85% over any view background preset, and at
  least 1.2:1 dimmer than `Text`, mitcad#1101; in the Docked layout its
  `TextHiddenDocked` #636870 / #9398a0, at least 4.5:1 on the solid
  surfaces and on the Rows background's box under its hover tint, further
  from `Text` than `TextHidden` and at least 2:1 from it on the dark
  theme, mitcad#4676; a selected hidden Docked row's `TextHidden` at
  least 4.5:1 on the selection's band over the panel and over the Rows
  background's box, active and inactive, mitcad#4723), every fill under its text
  and every badge under its mark at least 4.5:1, in both appearances;
  the domain palettes (components, rule blocks, Print Analysis, the
  search match, the joints) at least 12° of hue from the error's red
  and the warning's yellow, unless gray.

## 6. Lists and trees

Every list and tree of the app has one compact indentation (mitcad#1214;
before it, most kept the style's 20 to 30 pixels a level and put their
items far from their headings). It is defined once, in
`app/framework/PanelTree.hpp`, by what the view shows:

| Kind | Indentation | What it is | Examples |
|---|---|---|---|
| **Tree** (`panel::Indent::Tree`) | 16 px a level (`kTreeIndentation`) | Nested levels that fold | Browser, Projects panel, the component and folder pickers, the Parameters and Property Sets tables, Keyboard Shortcuts |
| **Grouped list** (`panel::Indent::GroupedList`) | 12 px (`kGroupedListIndentation`) | One level of items under their groups' headings | Materials window, Printers and Processes managers, the rule palette, a print value's choices, the Keyboard and Mouse Overview |
| **Flat list** (`panel::Indent::Flat`) | 0 | Rows without children | Version History, Command Search, the command panel's lists |

The indentation also sets the gap between a fold arrow and its item's
icon or text: every style draws the arrow centred in the indentation's
step, and the item begins at the step's end. The Projects panel's tidy
gap is nothing but its 16 px step (mitcad#393; no delegate, style sheet
or spacing of its own), so every tree has that gap, and a grouped list
whose headings fold a slightly smaller one; the styles' 20 to 30 pixels
were what left the arrows far from the names. A flat list has no arrows.

1. **Where it is made.** Every `QTreeView` and `QTreeWidget` calls
   `panel::setCompactIndentation(view, kind)` where it is made (a
   subclass may call it in its constructor), and never
   `setIndentation` with a number of its own.
2. **Only the indentation.** The helper changes the indentation and
   nothing else: a view's root decoration, folding, item flags and
   headings stay as the view sets them. A grouped list whose headings
   fold (the Printers and Processes managers, the Keyboard and Mouse
   Overview) keeps their arrows in its 12 px step: Qt's styles draw the
   branch arrow in a 9 px decoration centred in the indentation, so 12
   leaves it whole with a margin on each side. A grouped list without
   arrows (the rule palette, a print value's choices) hides the root's
   branch space itself, so that its headings start at the left edge and
   the items one 12 px step in. The Materials window does so for its
   places' headings, which never fold, while its class headings, a step
   in, fold by their arrows (mitcad#3179). An arrow that is drawn always
   folds: a list never shows one it does not let the user use. What the
   user folded stays folded when the list is rebuilt, also when a row
   moves to another place in the tree: a component moved to another
   parent keeps its row's state and its rows' states at the new place,
   and gets them back with Undo (mitcad#3632). A pasted copy of a
   component opens and folds as the copied component's rows do, matched
   row by row, and rows the source has not open as usual (mitcad#3665).
   A search opens the groups with a match for the time it lasts and
   leaves the user's folding as it was.
3. **The macOS frontend** follows the same values: an AppKit outline
   view takes its `indentationPerLevel` from the shared view's
   `indentation()` or from `PanelTree.hpp` (the Browser's
   `kTreeIndentation`), never a number of its own.
4. **The name keeps its width** (mitcad#4112). In a list with a name
   column and secondary columns (a place, a path, a description), the
   name column is as wide as the widest name of all the listed rows, also
   those scrolled out of sight; a short column that must stay whole (a
   shortcut) keeps its width too, and the secondary text takes what is
   left and is elided at its end with "…", the whole text in its tooltip.
   A name is cut only when it alone is wider than the room left beside
   the columns that stay whole. Secondary columns are never sized to their
   contents: one long line among the rows would leave every name a few
   letters. Command Search and Recent Commands follow this
   (`commandSearchColumns` in `app/framework/CommandSearchPlace.hpp`).
5. **A panel list never scrolls sideways** (mitcad#5543). A list or tree
   in a panel or a card (the drawing panel's layer list, Named views,
   Shows, Column Order) is as wide as its panel: its horizontal scroll
   bar is off (`Qt::ScrollBarAlwaysOff`), its last or name column
   stretches over the room the others leave, and a text longer than its
   room is elided at its end with "…", the whole text in its tooltip;
   rule 4 then applies within that width. Columns that do not fit the
   panel's least width go to a dialog (the drawing panel's Layer
   Properties…) or to the selected row's fields below the list, never to
   a sideways scroll. Only a dialog or a window the user resizes may
   scroll a wide table sideways.
6. **A column keeps its header's room** (mitcad#5572). No column of a
   table is narrower than its header's label needs whole (with the sort
   indicator's room in the sorted column); short columns of numbers, check
   boxes or limits are as wide as their header and values need, not a
   fixed guess, and the text column (a comment, a description) takes the
   table's free width, never less than its own header. A header or cell
   cut all the same (a column the user narrows) ends in "…", never in a
   clipped letter (the header view's text elide mode is set explicitly),
   and a cut text is whole in its tooltip. Edit
   Parameters follows this (`fitParameterColumns` in
   `app/browser/ParameterColumns.hpp`).
   No column is wider than its longest text needs (mitcad#5632): a name,
   formula or value column is as wide as its longest text (numbers on
   their decimal axis), up to a most of its own, never a fixed guess that
   cuts every formula while the short columns stand half empty; only the
   text column takes the free width. A formula cut all the same loses its
   middle, not its end ("XLOOKUP(Sys…Socket_Top)"), so that the name it
   ends with stays in sight, and is whole in its tooltip. A column of row
   buttons has a header too: the buttons' icon, its tooltip saying what
   the buttons do and why some are dimmed.
7. **Read-only text beside a name** (mitcad#5756). What a row's name
   stands for elsewhere (Edit Parameters' `from Tube_Diameter` beside a
   driven dimension of a linked projection) is drawn in the name's cell
   after the name, a gap of two spaces between them, in `TextSecondary`,
   cut at its end with "…" where the cell ends and left out when the name
   alone fills the cell; the cell's tooltip says it whole in a sentence.
   It is not part of the name: the rename editor holds the name alone, and
   sorting and the name's search read the name. The column's width counts
   it in (rule 4), up to the column's most.

**Browser rows** (mitcad#2223). A Browser row reads, from the left: its
component's color bar, the fold arrow, the **Show** eye, the icon, the
name (elided with "…" when the room ends, in full in its tooltip), then,
for a component, the **Activate** radio button and its design policy's
badge (mitcad#4042: Hybrid, Component, Assembly or Custom, told apart by
shape as well as word: solid, outlined, faintly filled, dashed; Preferences
› General › Show design policy in the Browser, off by default), and after
them the Make tab's marker, the geometry link marker and the fx badge of a
row with expressions. Two
preferences under Display move the two controls: **Browser Activate
button** and **Browser Show eye**, each **Classic** (the places above, the
default in every layout and background) or **Right**: one column at the
right edge of the visible row, 8 px in from it, the same x on every row
whatever its depth or name, also with a horizontal scroll bar. When both
are on the right, the eye is left of the radio button, and every row keeps
the radio button's place so that the eyes line up. The name is elided a
gap before the column; the design policy's badge, the fx badge and the
Make marker stay after the name. With the Rows background every row's box reaches the column at the
card's right edge, and the card's width counts the column in.

**The Browser's scroll bar** (mitcad#425, mitcad#5571). On its card
(the Card background, and every other list in a card) the vertical
scroll bar is at the card's right edge, inside the card's margins. With
the Rows background it is at the card's left edge, beside the rows'
start, next to the rows' boxes, on a box of the material of its own.
Either way it is
inside the card's rectangle and paints no track ([chapter 9](#9-corners)).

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
button's hover ([States](#17-states): the text color at about 8 %, the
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

**A configurable component's gear** (mitcad#2778). The row of a
component that has options to change ends with a gear button, the
`settings` icon at the row's icon size, after the name and the row's
other parts after it (the Activate radio button in Classic, the Make
marker, the fx badge), a gap before it. It shows while the pointer is
over the row and on the selected rows, and its place is kept on the row
whether it shows or not, so that the name is elided as far as with it and
nothing moves when it comes. Its tooltip is *Edit Options*; a click opens
the component's options as a tool card (Edit Options, [Cards](#14-cards)),
as the context menu's Edit Options… does, and selects nothing. Its place
is logged with the row's other parts (`Browser gear <path> at x,y`).
When the gear shows (mitcad#2865): only on a component whose Edit
Options card has fields (or says what is wrong with its values), that
is, a library part or a linked design
inserted with options whose source design has a published parameter or a
configuration option (with the rows of its table to choose); the model
says so in the `components` query's `has_options`. Any other row (a
library part or a linked design without options, a component of the
design's own) has no gear and keeps no room for one, so that its name is
not elided earlier for a button it does not have. A library part's and a
linked design's context menu still offers Edit Options…, whose card then
says why the component cannot be configured.

**A feature row's sketch buttons** (mitcad#3199). With the preferences
Show used sketches under their features and Show sketch buttons on
feature rows (both off by default), a feature row of the Features folder
ends with a button for each sketch row under it, the sketch row's icon at
the row's icon size, 12 px after the row's other parts (more than their
4 px gap, so that a click meant for the row does not hit a button) and
2 px apart, whether the row is open or folded. The pointer on one tints it
faintly and its tooltip is the sketch's name with its row's tooltip. The
click the preference names (a double-click by default, as on any row, or
a single click as the other inline buttons) opens the sketch as its row's
double-click does, a right click shows the sketch row's own menu; like
the eye and the gear, a button takes its press and selects nothing, and
the rest of the row selects the feature. Where the row has no room for a
button each beside its whole name, the buttons give way to one button,
the first sketch's icon and the count in the fx badge's font, whose click
shows the sketches' names as a menu (a right click on a name, the Menu key
or Shift+F10: its menu); Alt+Down on the row shows that menu from the
keyboard. A row without sketch rows under it has no button. The places
are logged (`Browser sketch button <sketch row's path> at x,y`, `Browser
sketch list button <path> at x,y`).

**A component's variants in the Browser** (mitcad#2691). Variants of a
component (the components a per-occurrence option makes,
[parameter-forms.md](parameter-forms.md#per-occurrence-options)) are one
component to the user: where two or more of a family's occurrences are
siblings (in one folder, or in none), they go under one row with the
component icon and the family's name, open when it first shows, where the
first of them is. The row is a heading: no eye, no Activate button, no
rename; it reads the family's name, a middle dot and how many
occurrences are under it (`Cable box · 3`), so that it does not read as
one component's row, and it is grayed while none of its occurrences
shows. Under it a row says only what tells its occurrence apart: an
occurrence that keeps the name MitCad gave it is named after the family,
numbered among the family's occurrences of one parent in their order
whichever variant each places (`Cable box:2`, not every one
`Cable box (Shelf A):1`); one the user named keeps that name. Then a
space, an em dash, a space and its per-occurrence values as `Name =
value`, joined by `, ` (`Cable box:2 — Label = Shelf A`), empty values
left out. Under the family's row, which names the family, such a row
leaves the family's name out and starts with its number, and a single
value of its own goes without its name (`:2 — Shelf A`; with two,
`:2 — Label = Shelf A, Slot = 2`), so that a narrow Browser still shows
what differs; a row alone keeps both. Its full name (`Cable box:2`) and the
values are in its tooltip; where the
room ends its text is elided in the middle, so that its number's start
and its values stay in sight. The shown name and the values are not
part of the name: a rename in place leaves them out, and one that leaves
the shown name as it was renames nothing. The family is one component to
the user, so it has one color: every variant's rows, bars, timeline band,
section caps and Component Colors take the family's first component's
color (`componentColorIndex`), the family's row its bar too; a variant
never takes a palette color of its own. A color chosen in a component's
**Color ▸** menu (mitcad#3134) is a slot of the component palette stored
with the component (its family's first component for a variant) and comes
before the automatic one in every one of those places.

**Browser row spacing** (mitcad#2513, Preferences › Display, beside
Timeline) sets the rows' height in both layouts, every row the same:
**Standard**, the default, the layout's own height (Floating at least
26 px, Docked at least the panels' row height, `panel::kRowHeight`, or the
style's height when a larger text or icon size needs more); **Compact** a
fifth less, never below the icon's or the name's height plus 4 px, so
that the icon, the name, the eye and the radio button stay whole inside
the selection's band and the Rows background's box; **Comfortable** a
quarter more (`spacedBrowserRowHeight`). Only the height changes: the
parts stay centred on the row, the indentation and widths as they are. A
change applies at once in every window; the row at the top of the view,
the selection and the open folders stay. The History list has a setting
of its own, **History list row spacing** (mitcad#4121, beside Browser row
spacing), with the same three heights from the same rule for its rows
alone; each list is independent of the other, so a dense Browser and a
roomy History list (or the reverse) are both possible. The History list's
marker bar, its handle and its reach stay as they are at every height.

**A hidden row** (mitcad#1101, mitcad#4126, mitcad#4676): a Browser row
whose item is not shown (a body, sketch, construction item, component or
folder whose eye is off, or hidden with its folder or occurrence) has its
name in a grey and its item icon faded to 40% opacity, as the dimmed eye
of a row only Isolate or a hidden occurrence leaves out. The grey is the
layout's:

- **Docked**: `TextHiddenDocked` (#636870 light, #9398a0 dark), about
  2.9:1 and 2.4:1 apart from a shown name's `Text`, so that the whole
  name, not only the icon, sets the row apart at a glance (GitHub
  mitcad/Mitcad#1612). It keeps 4.5:1 on the solid panel, the window, the
  raised controls and the Rows background's box under the pointer, see
  [the checks](#5-the-checks). The native macOS rows' "dimmed" tone
  takes it too.
- **Floating**: `TextHidden` (#4c525c light, #d0d4da dark). A Floating
  card lets the view show through, and the name keeps 4.5:1 on it over
  any view background, so it cannot be dimmer: the faded icon is what
  sets the row apart most there.
- **On the active component's tint** (a hidden header of the active
  component while the highlight is on, either layout): `TextHidden`, the
  grey that keeps 4.5:1 on every component color's tint;
  `TextHiddenDocked` would not.
- **On the selection's band** (a selected hidden row, or the row whose
  menu is open, either layout; mitcad#4723): `TextHidden`. The band is
  the action blue at 30% over the panel (24% in an inactive window; with
  the Rows background 30% or 16% over the row's box), the same for every
  component palette. `TextHiddenDocked` reads only about 3.5:1 (light)
  and 3.3:1 (dark) there; `TextHidden` keeps at least 4.9:1 and 6.3:1
  and stays dimmer than a selected shown name's `Text`. Once the row is
  no longer selected its name takes the layout's grey again.

Names stay Regular in both states ([Typography](#10-typography)): the
difference is the grey, not the weight. The eye is not faded: it keeps
its own on, off or dimmed state. A rolled-back or suppressed feature's
row, gray as the hidden ones, takes the same grey and has its icon faded
too; a shown sketch's construction curve, gray for being construction,
takes the grey and keeps its icon whole. The History list and the other
lists that borrow the Browser's row painting (the drawings panel) keep
`TextHidden` and their icons whole.

**The active component's highlight** (mitcad#2618, Preferences ›
Display › **Highlight the active component in the Browser**, off by
default). While it is on, the header row of the active component (the
root's, or each occurrence of the active component: the rows whose
**Activate** radio button is on) is tinted with its component's color,
the color of its bar, at one intensity: the color at 25% over the row's
surface (`browserRows::activeComponentTint`), so that it is a pale tint
on a light theme and a deep one on a dark theme. It is a category color
with its legend, the bar beside it, not the accent: the selection's band
stays the one accent fill. 25% is the most that keeps the names' colors
(`Text`, and `TextHidden` of a hidden component, also in the Docked
layout, where a hidden header on the tint keeps `TextHidden` instead of
`TextHiddenDocked`, mitcad#4676) at least 4.5:1 on the
tint in both themes with every component color, also under the Rows
background's hover tint. With a pre-made accessible or a custom component
palette (mitcad#3134) a color that would leave them under 4.5:1 at 25%
is tinted less, the most that keeps them
(`browserRows::activeComponentTintAlpha`); Default's colors keep 25%. Only the active component's headers are tinted,
never their folders or items. In the Docked layout and the Floating
Card the tint fills the row where the selection's band would be; with
the Rows background it fills the row's box, under the owner's mark and
the pointer's tint. A selected header shows the selection's band (or
box) instead, and its tint again once the selection moves to another
row while it is still active. The tint follows every activation, also
the new component New Component activates. Off, the rows look as before.

**Dragging Browser rows** (mitcad#2103, mitcad#2104, mitcad#2532,
mitcad#3194). While rows are dragged, the Browser draws where they would
go on the row under the pointer: a 3 px line before or after the row when
they go among its siblings (before it in the row's upper half, after it in
the lower half; on a sibling component's row only its top and bottom
edges, 30 % each, its middle being a parent change), a frame around the
row when they go into it; both in `DropAllowed`, or in `DropRefused` with
the no-entry cursor where they may not go, and a refused drop changes
nothing. Component rows go into another component's row or the root's as
their new parent (mitcad#3194): the model decides, as it does for Move to
Component, and the target's name takes the frame's color too; where it
refuses, its reasons, in words, are in a note under the row (over it at
the view's bottom) while the rows are over it: a box in `Raised` framed
in `DropRefused`, the text in `Text`, wrapped to the view's width. A
dropped parent change that needs a choice (a rigid group's other
members) asks it before anything changes, as the dialog would. A drag moves rows only where their order
or their container means something to the model, and the line stands
for that place: component rows among their siblings and into folders,
bodies into body folders, a lathe setup's block of manual G-code among
its own setup's operations and blocks (the line under the setup's own row
being the program's start). A row whose place belongs to another owner is
refused there rather than moved with a second meaning: a block of manual
G-code is not dragged into another setup, whose operations it does not
follow. One drop is one undo step. (A CAM operation's drag, mitcad#1013,
still shows only the closed hand, onto the operation whose place it
takes or the setup it goes last in.) A selection set's row
(mitcad#3261) takes any rows a set takes, also of several kinds at once,
as links: the frame and the set's name in `DropAllowed` while the set
lacks one of their items; in `DropRefused` otherwise, with the note
saying why (the set has them all already, or they are no rows a set
takes). A set's own item rows are links and are not dragged.

**Dragging parameters in Edit Parameters** (mitcad#4501). User parameters
dragged in the Parameters table show the Browser's frame around the row
under the pointer, the rounded 2 px frame of a drag into a row, kept
inside the view: in `DropAllowed` where a release puts them in a group
(a group's row, a parameter's row in it, the User Parameters row), in
`DropRefused` with the no-entry cursor where it changes nothing (Model
Parameters, Published, the grouped views); a refused drop changes
nothing. No line between rows: the table's order is the sort's, not the
user's. The frame follows the row under the pointer while the view
scrolls or opens a group during the drag, and goes over blank space, when
the drag leaves or is canceled, on the drop and when the rows are built
again. Any other table that takes dragged rows into its rows follows the
same rule.

**The History list** (mitcad#2427, Preferences › Display › Timeline:
History list) is the timeline as a tree of the left column, under the
Browser: a row per timeline item, the first at the top, painted by the
Browser's own row delegate (`browser/BrowserRows.hpp`: no second
painting of a row), so its selection band, owner's mark, component bar,
fx badge and eye are the Browser's, the eye where **Browser Show eye**
puts the Browser's. A feature's state is its name's color role and the
level's badge on its icon, as in the Browser (failed, warned); a
rolled-back or suppressed feature has the hidden rows' gray, a suppressed
one is struck through; a search match has a tint of the search's color.
A timeline group is a folder row (Tree indentation, its fold arrow) with
its features under it; a run of features the filter hides is one gray
row. The marker is a 2 px bar between two rows in the strip's marker
color, its handle at the bar's left end in the handles' color; a press
within 4 px of the bar takes it. Its buttons (playback, filter, search)
are one row above the list at its left, and the search's field a row of
its own under them, as wide as the panel.

**A cell that stands for several features** (mitcad#4578, a Build mount
made by Mount Component): one timeline cell, and one History list row,
for features that need not be one run (a mount's joint, its points and
holes, its fasteners' parts and joints), read from what made them, never
a timeline group. It is a container for what one operation did: besides
the features the operation made, it holds what it packed with them
because they came from it (a mount: the mounted component's mount setup
frames, made for the mount or carried by a copy it pasted, and the own
features of a copy the mount made), none of them left beside it. What
several such cells share is in the earliest one only. It stands where its leading feature is (the mount's
joint), with its tool's icon and its text ("Mount Bracket"); its members
have no cell or row of their own. Its state is the worst of its members',
as a folded group's, and it is selected, marked or found when one of them
is. A click edits the whole (the tool's panel) and selects the cell, a
double-click does the same, it is not dragged, and its context menu is
its leading feature's, with what a member's menu offers for the whole: a
mount whose points and holes are out of date shows their warning on the
cell, and the cell's menu offers **Bring the Holes Along**. **Delete** on it deletes the whole, never its
leading feature alone (a mount: everything it made goes, the component
stays where it is), in one undo step, without asking.
**The pointer resting on it** opens, instead of a tooltip, **a list of
what it contains** right above the cell (below it when there is no room
above): a card of the tool cards' template (*A list that opens on hover*
in [Cards](#14-cards)), its title the card's header, and a row per
member, icon then words, members of one kind together in a fixed order
(the joint, the points, the holes, the component, its setup frames, a
copy's own features, the fasteners). Each row says what the item is and
its name ("Hole: Hole 2", "Mount setup: mount:base"), never an id, and
starts with the colour mark of the component it belongs to: the
timeline's component colour, as the Browser's bar (none for the root's
features, as the timeline's cells, and none while None is chosen in
Component colors), so that a row in the mounted component reads apart
from one in the profile. The
pointer on a row marks that item in the view as a timeline cell's hover
does; a click on a row edits that item. Where editing an item on its own
ends the whole, the click asks first (the Warning dialog above) and opens
the item's own panel on Continue; an item the whole holds but does not
write over (a setup frame, a copy's feature) is edited directly, without
asking, the whole kept. Delete on the cell leaves those items, loose
again. The list closes a moment after the
pointer has left both the cell and the list, on Esc and when a row is
clicked.

**A sketch's work steps above the timeline** (mitcad#5214, Preferences ›
Display › Sketch steps: Above the timeline): while a sketch is edited the
timeline stays in its place, for reading only (hover and tooltips, no
click, drag or key taken), the edited sketch's cell drawn as a selected
one. The step list goes above it without changing the size of any panel,
card or the view: over the view in a capsule card of the bar's template
right above a strip in the design window, centered over the sketch's cell
and moved inward at the timeline's ends; at the top of the timeline's
place (over its buttons' row) for the History list and for a timeline in
a window of its own. Outside sketch mode a sketch's steps are a list that
opens on hover (*A list that opens on hover* in [Cards](#14-cards)) above
its cell or row, its title the sketch's name, for reading only: a click
on a step opens nothing.

**An empty list says how to fill it** where the way is not in sight
(mitcad#2083): one short line, "No … yet." and the action, in the
placeholder text color at the view's top left (the Configurations
window's Options and Rows, the Render Appearances panel's Favorites:
*No favorites yet. Right-click an appearance to add it to Favorites.*;
the Projects panel, which lists the open projects only, with none open,
mitcad#2469: *No project is open. Open a project's design, or a project
with Open Project or from the Start page, and it is listed here.*).
A list that is empty only because a search or a filter matches nothing
needs no text.

**A table whose rows are typed adds them in an empty row** (mitcad#2202,
the Parameters window's User Parameters): the group ends in one empty
row whose first cell shows what it makes ("New parameter") in the
placeholder text color, last whatever the sort and hidden while a search
or a filter narrows the rows. Its cells are edited in place; Tab goes to
the cell typed next (the name, then the value) and Shift+Tab back; Enter
makes the row, which then takes its place, and a new empty row takes the
keyboard. What is refused stays typed in the row with the reason in the
window's message line; no button or dialog of its own adds a row.
The one exception to "last" (mitcad#4495, GitHub mitcad/Mitcad#1575): a
group of the user's own (a Parameters group) whose context menu's
**Add User Parameter** was chosen gets its empty row at the top of the
group, after its subgroups, so that it is typed where the user pointed;
the row made takes its place in the sort within that group. Each such
row keeps what was typed in it while another one is typed in, and one
with nothing typed goes away when another one takes the keyboard.

**A row's delete button** (mitcad#2202): a flat button with the `delete`
icon at the end of the row, in a narrow column of its own that sorts
nothing, on every row that can be deleted; the column's header is the
same icon, its tooltip saying when a button is dimmed (mitcad#5632). It
takes no focus. While the
row cannot be deleted it is disabled, its tooltip saying in words what
keeps it. Deleting asks nothing where Undo brings the row back. The
button is matched by **Delete** on the row's context menu and by the
Delete key (also Backspace on macOS) on the selected rows while the
table has the keyboard and no cell is edited (mitcad#3177): the same
delete, one undo step for all the rows, and while a row cannot be
deleted the menu's Delete is disabled with the button's reason as its
tooltip and the key says that reason in the window's message line.

**A model path in a list** (mitcad#3255, Edit Parameters grouped by
model location): the names of its places from child to parent (the
sketch, the feature, the body, the component's occurrences up to the top
one), joined by an en dash between spaces (`Sketch1 – Extrude1 – Body1 –
Peg:1 – Asm:1`); a place that does not apply is left out, never shown
empty. A right-click on one of the names offers that name's own entries
(Find in Browser, Find in Timeline) when it has the destination; a
right-click elsewhere on the row offers each name's in a submenu named
by it; a row without a model place offers none.

**A window of its own takes the design's Undo and Redo** (mitcad#3177):
a separate window that changes the design (Edit Parameters) handles the
main window's Undo and Redo keys, as configured, while its table or list
has the keyboard, and runs them as the main window would (an open
panel's own steps first); a cell's or a field's editor keeps the same
keys for its own text.

**A window's message line takes no room while it is empty**
(mitcad#2202): it is shown with its text and hidden again when the text
goes, so the rows above it and the buttons below it do not move apart
by an empty line.

**Columns: the name keeps its room** (mitcad#2096). In a list with
several columns, the name column (the command, the item) stretches and
takes the room left; every other column is as wide as the longest text
its rows show, never as wide as the longest text it could show (Keyboard
Shortcuts' Context once took the width of all four contexts joined and cut
the commands to "Ke…"). The view is never narrower than its name column's
longest name needs beside the other columns, so the window's smallest
size still shows whole names (`ShortcutDialog::fitColumns`).

**A list's header gives way to its rows** (mitcad#5158). A list in a
panel whose height follows the room the panel has (a drawing view's Shows,
with its Hidden and Tangent check boxes beside the names) shows its column
header only where the room has the header and the list's least rows
together; in less room the header is hidden and the rows keep the room, so
the list at its least shows as many rows as a list without columns and the
panel does not scroll because of it. The columns keep their widths with
the header hidden, and each box's tooltip names its column
(`DrawingWorkspace::addShows`). A panel with a box column beside its names
is no narrower than before, and the name keeps its room there too
(mitcad#5377): while the list is open, a panel whose width the user drags
is at least as wide as the list's longest name needs whole beside the box
columns (every row's, also under a folded one, so that unfolding a row
does not widen it; up to the panel's widest); the width the user chose is
kept and comes back when the list is folded or the panel shows something
else (`DrawingWorkspace::fitPanelWidth`). Each box of a row is reached
from the keyboard: a click on a row makes its name's cell current, Right
and Left move the current cell between the name and the boxes, Up and
Down keep its column, and Space checks or clears the current cell's box
(`ShowsTree`). On a row with rows under it, Right on the name keeps the
tree's own meaning (unfold, then into the first row); that row's boxes
are reached by Up and Down from the boxes beside them.

**On paper the name keeps its room too** (mitcad#2116). A printed list
(the Cut List, Bill of Materials and Sheet Metal PDFs and prints, the
Keyboard and Mouse Overview's cheat sheet; `app/build/ListPages.cpp`)
has the page's fixed width, so when its columns are too wide together:

1. The other columns close up: each keeps its longest text and its gap
   after it shrinks from two average characters to one.
2. The name column (`ListTable::nameColumn`: the component, the command)
   takes the room left, and a name longer than that wraps whole onto a
   second line, broken after a word; the other cells of its row stay on
   its first line.
3. Only when the page still cannot hold the table is anything cut, with
   "…": a name longer than two lines at the end of its second line, and,
   when the other columns do not fit beside a name column of its header
   and a third of the page, the widest of the other columns, narrowed to
   one width. A short column and a header are cut only then.

A table that goes on to the next page repeats its caption there with
"(continued)", and its column header and rule under it (one shared
header at the top of each page where the tables share their columns).
The pages are laid out and painted in a fixed 1200 dpi reference scaled
to the device, with the fonts sized in its pixels (`kReferenceDpi`), so
that the saved PDF (300 dpi) and every printer give the same rows on each
page, the same column widths and the same lines; the rule under a header
is 0.25 pt on every device (`kRuleWidth`).

The ctest `repo.tree-indentation` (`tools/tree-indentation-check`) reads
the sources of `app/` (comments and strings left out) and fails on a
`QTreeView` or `QTreeWidget` made without the helper, counted per file
name (`Name.hpp`, `Name.cpp` and `Name.mm` together), and on any
`setIndentation(` or a number given to `indentationPerLevel` outside
`PanelTree.hpp`. A view that must differ is a recorded exception with its
reason (`kAllowed` in `check-tree-indentation.cpp`): today only a UI
test's fixture in `platform/macos/NativeTestInput.mm`.
`repo.tree-indentation-self-test` checks the scan on planted sources,
among them a view made without the helper.

**A grid's tile** (mitcad#5613; the component picker, Insert from
Library). A tile is its picture, its name under it and a dim line (its
sizes, system or library) under the name. The name shows whole in up to
two lines, centred, broken between words (inside a word only when the word
alone is wider than the tile); only what is left after the second line is
elided, at its end. The designs of one library often share a leading word,
so the words after it, which tell them apart, are the ones that must show:
at the default tile size and the default text the names of a library's
designs read whole without hovering. The tile is as high as two name lines
and the dim line, whatever the name, so that the rows line up; its text
width is the picture's and a little more, and at least about 17 characters
of the text's font, so that a larger text size widens the tiles rather
than cutting the names (`tileBox`, `tileTextWidth`, `tileNameLines` in
`library/PartGridLook`). A design without a picture shows the component
icon in its theme's colours, muted (0.7 opacity, its outline still at
least 3:1 on the tile) and centred at half the picture's size
(`paintNoPicture`), so that it reads as "no picture" on both themes; only a
picture still being read is the plain faint rounded square
(`paintLoadingPicture`). A whole library to get (a tile of the Libraries
group that is a library, not one of its components) shows the library
icon in the same way, so that it does not read as a component; a
component of a library not fetched yet has no picture until it is fetched
and keeps the component icon (`noPictureIcon`, mitcad#5651).
`part_grid_look` in app.unit checks the names' lines at several text
sizes, and the placeholders on both themes.

## 7. Principles

Chapters 7 to 19 are how the chrome around the 3D view is laid out and
drawn: in the Floating layout of Windows and Linux and in the shared Qt UI
on macOS (mitcad#1990); the Docked layout follows the same colors, type
and corners with its own panels. The values come from the code named with
each rule; a change of a value changes the code and this page together.
Where the code and a rule differ, the code is fixed: there is no list of
exceptions to these chapters.

- **The model is the picture.** The chrome is quiet: neutral card
  material, one accent color, no decoration. Color in the chrome means a
  state (chosen, focused, a status), never ornament.
- **One of each.** One top bar, one toolbar panel, one header per card,
  one bottom bar, one corner radius for every card and bar. A control
  is in one place; a second copy of it elsewhere is a fault.
- **Nothing moves by itself.** Switching workspaces, tabs or stages never
  moves the cards or the view: the panel and the bottom bar keep their
  heights, the cards their places.
- **Task first.** A workspace, a stage or a card shows what its task
  needs, in the order the task runs; settings come in context, not as
  rows of their own.
- **This page decides.** A new or changed toolbar, panel, card, dialog,
  text or color follows these chapters; a reference picture or another
  program never overrides them. A case they do not cover is added here in
  the same change.
- **Compact view behind its preference** (the maintainers, 3.12.2026,
  mitcad#3093). A wish to fit more on the screen by packing the chrome
  tighter at the cost of the design (a card or the toolbar panel cut
  around another control, a control moved out of its place, gaps, rows
  or margins below these chapters' values) goes behind **Compact view**
  (Preferences › Display, a check box, off by default) and is described
  with it here; the default layout keeps the design at every window
  size. Packing that does not harm the design needs no preference and
  belongs to the default.
- **A click takes what is drawn; a press held still lists** (the
  maintainers, 3.12.2026, mitcad#3175). Wherever a click picks something
  (the 3D view, sketch editing, a drawing's annotation tools), a plain
  click and its hover take only what the user can see there: in a
  drawing, the view's visible lines and their ends, its circles and arcs
  (whose center a dimension measures to), its center marks and center
  lines, and hidden or tangent lines only where the view shows them;
  never a point it does not draw (a hole's center without a center mark,
  a hole's rim point, a seam's point). A round face seen from the side is
  taken (by its axis or its outline) only where the view draws one of its
  outlines, hidden ones only with hidden lines shown: a rounding the part
  hides is not taken by a click on its axis under its undrawn tangent
  edge (mitcad#3615). Where the view draws a straight edge along a round
  face's axis (a rounding's tangent edge with tangent edges shown), a
  click there takes that edge; a radius or a diameter still takes the
  face. A left press held still for the
  shared pick-list time (`kPickListHoldMs`, `app/view/PickList.hpp`) where
  several things lie within the click's reach opens the pick list
  (`view/PickList`): every one of them, the undrawn ones too, nearest
  first, each in words that tell them apart (*Center of Hole1*, *Rim
  point of Hole1*, *Seam point of Hole1*; from a dimension's first pick
  a round's *Tangent near point of Hole1* and *Tangent far point of
  Hole1*, the words of the Dimension tool's right-click menu, *Tangent
  Near* and *Tangent Far*, in sentence case, mitcad#4285); a row chosen is taken as the
  click's pick, Esc or a click elsewhere closes it, and the press's
  release clicks nothing. A point an annotation draws rather than the
  model is named by the tool that drew it in its Title Case name, not by
  a body (*Intersection of Edge Extension*: where the lines of an Edge
  Extension of two edges cross, which a dimension picks, mitcad#4117;
  *End of Center Mark* and *End of Centerline*: the outer end of a center
  mark's line and an end of a centerline, mitcad#4289). Where a detail
  view's circle cuts an edge is *Detail boundary point of Body1*
  (mitcad#4411). Where two edges the view draws cross (mitcad#4626) the
  row names both by what they are, *edge* or *circle* (an arc too), and
  their bodies, once when both are of one body (*Intersection of edge and
  circle of Body5*, *Intersection of two edges of Body5*, *Intersection
  of edge of Body4 and circle of Body5*); rows with the same words (the
  two crossings of one edge and one circle) are told apart by the point
  the hover marks with both edges.
  Where only one thing lies there and a click
  takes it, the held press stays a click. Hidden points are reached this
  way, not with a modifier key: Shift and Alt place a drawing dimension
  freely (mitcad#1362), and *Modifiers in a running tool* (chapter 3)
  rules out Alt and Ctrl.

### Context menus

How long a context menu may be (mitcad#5601). A menu taller than its
screen is never shown: Qt then wraps it into a second column beside a
large empty area and opens it from the screen's top over the window's top
bar.

- **At most 36 rows at its top level** for the items a person
  right-clicks most: a body or a face in the view, a component's or the
  root's row in the Browser. Entries and submenus count as rows,
  separators do not. 36 rows of the default font are about 960 px, so
  the menu opens in one column on a 1080 px screen with its task bar,
  with room left for the entries only some items add (a linked design's,
  a pattern copy's, Paste, Isolate Component).
- **Rarer entries go into a submenu named by their kind**, as the view's
  Solid, Construct, Make, Inspect, Delete and Hide and the Browser's
  Material, Color, Move to Folder, Sketches, Pose and a linked design's
  Link (mitcad#5640: Update Link, Update All Links, Choose Linked Parts…,
  Board Options… and the envelope's entries; Edit in Place and Open
  Linked Design stay at the top); never a *More…* at
  the end of the menu, and never a submenu of one entry: one entry alone
  is an entry of the menu itself. The entries a person reaches for most
  stay at the top level (Measure and Add Comment beside Inspect ▸; Edit,
  Move/Copy, Hide, Isolate, Delete).
- A submenu keeps its entries' own names (*Show All Sketches* in
  Sketches ▸, *Assembly Pose* in Pose ▸), so that the command search, the
  user guide and the menu say the same.
- Checked by `tools/ui-context-menu-fits-test.sh` (the view's menu on a
  body and the Browser's menu of a component and of a linked component
  placed twice and shown by its envelope, in a 1280 x 800 window on a
  1080 px tall screen, Floating and Docked: one column, inside the
  screen; the test driver's `expect-popup-fits`). A menu that grows
  is regrouped when it is changed, not when the test fails.

## 8. Spacing

The base unit is **4 px** (logical pixels; Interface size scales them).
Spaces are its multiples: 0, 4, 8, 12, 16, 24. A hairline (0.5 or 1 px,
the line between two groups, a border) and a 2 px nudge that centers a
part inside a control are not spaces.

| Space | Value | Where |
|---|---|---|
| View margin | 12 (`FloatingLayout::kMargin`) | between the window's or view's edge and every card and bar |
| Card gap | 8 (`FloatingLayout::kGap`) | between two cards, a card and a bar, the drawing's column and its card |
| Panel padding | 8 (`kPanelPad`, `Ribbon.cpp`) | inside the toolbar panel's card around its rows |
| Workspace block gap | 8 (`kPanelBlockGap`) | between the workspace block and the card beside it |
| Group spacing | 4 + the one-pixel line + 4 (`kPanelGroupSpacing`, 9) | between two groups of the toolbar panel |
| Card content | 8 at the sides and bottom, 4 under the header (`GlassCard::setContent`; 0 where the content starts with its own row) | between a card's edge and its content |
| Bar margins | 16 at the sides, 4 above and below (`GlassCard::barMargins`) | around a bottom bar's one row |
| Row spacing | 4 | between the controls of one row (tabs, chips, small buttons) |
| Kept apart | 12 (`kKeptApartGap`, `app/framework/UiSizes.hpp`; at least this at every Text size and Icon size) | the one exception to the row spacing (mitcad#4622): between Finish Sketch and Cancel Sketch, in the Sketch Palette's and the 3D Sketch Palette's footer (`sketch::finishButtons`) and between their toolbar buttons (`CommandDef::spacedApart`, `Ribbon::spaceApart`), so that a click meant for the one does not land on the other; the room is no hit area of either |
| Top bar spacing | 12 | between the top bar's groups |
| Preferences group inset | the style's layout margins at the sides and below; above too in the Settings window's pane, none under a dialog group's title (`insetPreferencesGroup`, `app/framework/PreferencesPageLayout.hpp`, mitcad#2561) | between a Preferences group's frame and contents that would otherwise reach it (Navigation's tabs); a group whose contents are a form keeps the form's own margins, which are the same |
| Preferences page height | at most what lets the dialog, and the macOS Settings window, open 690 high, what a 1366 x 768 screen shows below a title bar and above a taskbar (`PreferencesPageScroll`, `kPreferencesFitHeight`, `app/framework/PreferencesPageLayout.hpp`, `SettingsWindow::setMostHeight`, mitcad#25, mitcad#3285, mitcad#4770) | each page of the Preferences dialog and each pane of the Settings window in a scroll area of its own: a page taller than that scrolls up and down, never sideways, instead of growing the window; a new row never needs another to move |
| Preferences page width | the page with the window around it at most 1366 wide in the largest system font a supported platform uses (macOS's; mitcad#4770: the Display pane made the Settings window 1498 wide) | a row of several controls stays well within it (about 1000 px on macOS from the field column); a control that would make a row wider goes in a row of its own under it, as Compact view, Show hints in the message band and Always show corners in drawings do |
| Printed rule | 4 pt under the rule (`kRuleGap`), the rule 0.25 pt (`kRuleWidth`, `app/build/ListPages.cpp`) | between a printed list's column header and its rule, and the caption or row under it (mitcad#2096, mitcad#2116); a printed list is laid out in a fixed 1200 dpi reference scaled to the device (`kReferenceDpi`), so the PDF and the print break the pages at the same rows and give the columns the same widths (chapter 6, "On paper the name keeps its room too") |

## 9. Corners

Two radii, both in `app/framework/UiSizes.hpp`:

- **`kCardRadius` = 10 px**: every card and bar. The top bar's pills
  (the history pair, the menu, the indicators, Boost development), the
  toolbar panel's card and its workspace block, the side cards
  (Browser, Drawings, Render's cards), the bottom bars (the timeline,
  Render's Shots bar), the navigation bar, the Docked panels
  (`panel::kRadius`) and the Start page's backdrop. `GlassCard::kRadius`
  and `CapsuleFrame`'s default are it. A bar lower than 20 px takes half
  its height (it never draws more than half its height).
- **`kControlRadius` = 6 px**: everything inside a card or bar: buttons,
  chips, tabs (the toolbar panel's and the Docked toolbar's segmented
  and pill tabs), a group caption's highlight, search and text fields,
  the command panel's toggles, tiles and selection button, a result box,
  a hover or press highlight, a small badge, a selected row's band
  (`panel::kRowRadius`, `GlassCard::kBoxRadius`).

No card, bar or control draws a radius of its own: it takes one of the
two. A circle (a status dot, the comment pins) is not a corner.

A card's content paints no square page of its own inside the card's
rounded corners: a scroll area in a card is see-through, the card's
material showing through its viewport and page (`GlassCard::setContent`
makes them so; a page set into one later is made see-through after
`QScrollArea::setWidget`, which fills it), and the Start page's content
shows its backdrop's surface, kept within the backdrop's rounding
(`start::kContentPadding`, `start::contentInsideRounding`).

A scroll bar in a card paints no track either (mitcad#5571): the card's
material shows through it and through the corner between two bars. Its
handle is a rounded bar of the text color, about a third opaque (more
under the pointer and while dragged), inset across the bar, with half its
width as its radius; its arrows are small triangles on no fill, with the
hover tint of the control radius. The bar stays inside the card's
margins, so that the card's rounded corners stay the only ones. On the
Browser's Rows background, where no card is behind the rows, the bar has
a box of the card's material of its own, with the control radius, as each
row does. This is drawn by the application's style for every Floating
card's scroll bars (the Browser, Configuration, the command panel, the
tool cards; `IconSizeStyle`, `kCardMaterialProperty`, which `GlassCard`
sets); a style whose bars are transient (macOS) keeps its own, and over a
platform style other than Qt's portable one the bar keeps the style's
handle and arrows, without the track.

## 10. Typography

The application font (the system's, or the one chosen in Preferences ›
Display) at Text size is the base. Every other size is a factor of it,
so Text size scales them all.

| Use | Size | Weight |
|---|---|---|
| Body, row names, button text, field text, the toolbar panel's tabs | 1.0 | Regular (the shown tab DemiBold) |
| Card header, the workspace block's name, the Shots label | 0.95 (card header), 1.0 | DemiBold |
| Toolbar group caption (with ˅), the Docked toolbar's pill tabs | 0.92 | Regular (pill tabs DemiBold) |
| Labels under icons, the workspace block's "Workspace ˅", the workspace list's lines under a name, section headings, dim secondary lines | 0.85 | Regular (headings DemiBold) |

- **Dim text** is the `TextSecondary` role, never a lowered opacity of
  `Text`; a hidden item's name is `TextHidden` (the Docked Browser's rows `TextHiddenDocked`; in the Browser its icon
  faded too, [Lists and trees](#6-lists-and-trees)).
- **Section headings** inside a card, a side panel or a dialog are flat
  headings with a folding arrow, no box around the section: the heading's
  own text in sentence case ([Text style](#2-text-style), rule 1), at
  0.85, DemiBold, in `TextSecondary`. Never forced into capitals, by the
  text or by the font (no `toUpper`, no `QFont::AllUppercase`).
- **A command panel's sections** (mitcad#2691, `InputDef::heading`) are
  such headings, in every command's panel: a section runs from the input
  with the heading to the next heading, or to a list that shows its own
  title; a list with a heading shows the heading in place of its title. A
  click on the arrow or the text folds or opens it. A section of inputs
  that are rarely changed starts folded while they are as the command
  starts them (Split for Print Bed's Print bed while the printer's bed is
  used, Table Pattern's Placement by the columns X and Y on the XY plane;
  [Principles](#7-principles), task first), and then stays as the user
  leaves it. While folded, a line after the heading in `TextSecondary` at
  the same size always says what its inputs give (`256 × 256 mm, margin 5
  mm`), also before anything is picked, elided with "…" where its room
  ends and whole in its tooltip. The heading stands at the labels' left
  edge, with its line or without. An error under one of its inputs, or the
  keyboard sent to one, opens it. The panel's message leaves out a line
  the folded line already says (*No printer chosen: …* under *Print bed
  256 × 256 mm (no printer chosen), margin 5 mm*), and shows it again when
  the section opens.
- **A command panel's message** (its information, hint or problem) is as
  high as its text, never a box of a few lines that scrolls, up to its six
  lines (`CommandMessage::kMaxLines`, mitcad#2691).
- **Text is never cut in height.** The application font can be larger
  than Text size says: the system's own text size (Windows' Accessibility
  › Text size) enlarges it at Text size 100 %. A fixed height that holds a
  line of text (a button's, a field's) grows with the system's text size
  too (`uiRoomSize` reads Windows' setting) and is at least that line in
  the widget's own font plus its border and padding (`uiTextRoomSize`). A
  widget that places its own labels gives its real height for its width
  in its size hints, not only in `heightForWidth`, and a box with a height
  for width in a column that may be narrower than its minimum width has no
  minimum width there (`QSizePolicy::Ignored`), so that its height is the
  one for the real width (mitcad#2956, the Measure panel's selection
  buttons, Selection Filter and result rows, the Hole panel's fields).
- **Name and value rows keep their values on their lines.** Rows of a
  name and its value (an inspection's result rows) line their values up
  in one column after the widest name of the whole card, its groups'
  rows included (their indent counted), the numbers on one decimal axis
  (*18. Alignment*, mitcad#4540). Where the values' block leaves the
  column less room than the longest name, the column narrows and a longer
  name wraps at its spaces inside it, its value beside its first line.
  Where the card is too narrow even for its names wrapped at their widest
  words and its values' block, every value goes under its name, never
  some rows only, so that the column and the axis are never broken by
  one long name or value. (This replaces mitcad#3723's narrower column
  with a long name running past it.)

## 11. Icons

- Line icons from the SVG sources in `app/icons` (`themeIcon`; MitCad's
  own drawings, MIT): 24 × 24, a dark outline of 1.3, blue solids,
  the action's mark (a plus, an arrow, a turning arrow) in the theme's
  action blue (`Action`, #1a6ee0 / #5aa2ff), drawn for the
  backdrop they stand on (`IconBackdrop`); one stroke weight across a
  row. An add command's plus (`add`, `new-design`) is the action's mark
  (source #e07b1a, the `Action` role, drawn in the action blue), never the
  success's green or another status hue
  (mitcad#5576, "4. Colors" rule 1; `app/tests/icon_colours.cpp` finds every
  plus an icon draws and refuses a status colour on it). A command without an icon gets one drawn in this style, never
  third-party art.
- **Colors are roles** (mitcad#230, mitcad#5605): every color of a
  source stands for a role (`IconRole`, `app/framework/Icons.cpp`) drawn
  in that role's color of the theme, not as written. The sources draw
  the action's mark in orange (#e07b1a); the app draws it in the action
  blue, so that a reviewer judges an icon by the app's picture, not by
  its source. The only warm colors an icon shows are the construction
  amber (planes, construction lines, measuring) and the warning's yellow;
  the status colors that keep their own color are a blue (#2a5cc0)
  and a purple (#8a3cc8), none of them warm (`app/tests/icon_colours.cpp`). A new
  source color gets a role, or is added to that list in the test.
- **A mark over a shape** (mitcad#3474): the dark theme draws the white
  (hollow) fill see-through, so a mark, a badge or a card drawn over
  another shape (the information mark, a shield, a front card) does not
  hide it there. The shape under it ends at the mark's outline (its path
  cut where the mark sits, the cut lying under the mark's own outline),
  so that no edge shows through on either theme.
- **Sketches** (mitcad#2785, GitHub mitcad/Mitcad#715): a sketch is told
  apart from the solid features by its hue, so that it is found in a long
  timeline, and by its shape with the colours muted. The sketch pencil is
  drawn in the sketches' violet on the commands and the features alike
  (owner, mitcad#2869): Create Sketch (`sketch`, `sketch-locked`) is the
  violet pencil over a pale plane, and a 2D sketch feature in the timeline
  strip, the History list and the Browser (`sketch-feature`,
  `sketch-feature-locked`; `featureIcon`) is the same drawing; a 3D
  sketch feature (`sketch-3d-feature`, `sketch-3d-feature-locked`) a
  route rising out of the plane, drawn by the same pencil; the 3D sketch
  command's pencil stroke (`sketch-3d`) is violet too. Finish Sketch keeps
  its check over the plane (`finish-sketch`, no pencil).
  The pencil is the icon role `SketchAccent` (source #a040d0): violet,
  #922fc0 / #dc80ff (one hue: the dark theme's a clear, fully saturated and
  lighter violet, never a greyed one), at least 3:1 on the surfaces and the
  hovered fill, at least 45° of hue from the action's and the selection's
  blue, the construction amber, the status hues and the search's teal. Its
  strength is the blue pencil's (`Pencil`), so that the Sketch button sits
  calmly beside its neighbours: the outline solid, the fill the violet at
  25 % / 35 %; its strokes have the common 1.3 weight (no width of their
  own above it). The plane under it stays the pale surface (`PaleSurface`,
  #dbe7f7) with the common outline, never a violet sheet, and no drawn
  contour or end points. No other icon uses the violet (the sketch
  editor's idle pen pointer is the same sketch pencil, "4. Colors",
  mitcad#3609); the pencil of
  other commands (Edit, Save As) stays the blue `Pencil`, and the sketch
  tools inside a sketch keep the sketch blue (`Sketch`). The pencil leaves
  the lower right corner free for the lock and the Browser's status badge;
  the timeline's badge (upper right) may cover the pencil's back end, and
  its tip and the plane stay in sight.
- **Exception** (owner 21.11.2026, mitcad#2159): the top bar's Discord
  pill (`DiscordButton`) shows Discord's official logo mark in white on
  Discord's blurple, unchanged, as Discord's brand guidelines allow for
  linking to a Discord server (`third_party/brand-marks/README.md`). No
  other button, menu entry or command shows a third-party mark; the Help
  menu's MitCad on Discord keeps MitCad's own `community` icon.
- **One icon, one meaning** (mitcad#3342, GitHub mitcad/Mitcad#1123): an
  icon stands for one action or one thing. Two commands share an icon
  only when they are the same action or act on the same thing (Home,
  Set Current View as Home and Reset Home; a sketch tool and its Edit
  command; the libraries' dialogs), never because their names sound alike:
  the sketch's Project (`sketch-project`), Project Again
  (`sketch-project-again`), Clean Up Projections
  (`sketch-clean-up-projections`) and Clean Up Stale Projections
  (`sketch-clean-up-stale-projections`) are four drawings of one family
  (the sketch plane and the projected curve, each its own shape above it),
  and `project` is the project symbol only (a folder holding a design's
  body: the project indicator, the project lists). A related command
  keeps its family's drawing and changes the part that says what it does
  (Stop Recording is Record Macro's page with the stop square; Insert
  Points is Insert DXF's plane and arrow with points). The part that says
  what it does is large enough to tell the family apart at 16
  (mitcad#5503): Insert DXF, Insert SVG and Insert Points draw their
  drawing's outline, curve or points above the plane, not on it; Insert
  Component, From an Open Design…, Component from Web… and Insert Board…
  keep Insert Component's arrow beside a block, a design's window, a
  globe and a circuit board. Commands that write different things keep
  the action's mark and draw the thing they write (mitcad#5573): Export's
  arrow out of a box (in the action blue), a design's page with a block (Save Component
  as Design…), one joined body (Save as Single Body…), a tool holder, a
  fixture and a mesh; a thing's bare drawing (the component's box) stays
  the thing's, and a command acting on it adds its action (New
  Component's plus, Move to Component's arrow in). A view command other
  than Fit does not draw Fit's corner brackets (mitcad#5602): Zoom to Scale… is the zoom's magnifier with a
  length above a ruler. A family's part that says what it does is large,
  not a middle of a few pixels at 16: Pose Component… is the component's
  box with Move's arrowheads at the edges, Move/Copy the cross of
  arrows. A linked design's Show as Envelope… and Show All as Envelope…
  draw the Envelope's light skin (`envelope`), the thing they show, and
  Show in Full beside them keeps the component's box (mitcad#5620). A newly added command is checked against the commands beside it
  in its menu, not only against the reviews' records. A command shows the
  same icon wherever it is offered: a menu that adds an entry of a command
  directly (the Browser's and the timeline's context menus) takes its key
  from where the command's definition takes it
  (`app/sketch/ProjectionIcons.hpp`), and a Start page tile or a banner
  uses the command's or the thing's key. A Start page row that runs a
  command (Resources) takes the command's name and icon from its
  definition, so that one command has one name in the menus and on the
  page (mitcad#5576, `app/files/StartResources.hpp`); only its dim line is
  the page's. With the colours muted, the
  outlines of icons that can stand side by side stay apart at 16, 24 and
  30 (`app/tests/distinct_icons.cpp`). The review and its record:
  [app/COMMANDS.md](../app/COMMANDS.md), "One icon, one meaning", and the
  decisions on the icons it noted for a later look (mitcad#3440), "The
  icons noted for a later look": a key named like a thing (`web`, the Web
  feature) is not another command's because of a word in its name (Web
  Viewer…, User Guide).
- The thin outline (mitcad#2092): the toolbar's buttons (Floating and
  Docked, a collapsed group's too) and the timeline draw the sources'
  outline at half its width, 0.65 in the 24 grid (`kThinOutlineWeight`,
  applied when the icon is drawn, `themeIcon`'s outline weight); the
  action, sketch, construction and status strokes keep theirs. The
  Browser, menus, the top bar, cards and dialogs keep 1.3. A command
  button draws `commandButtonIcon`; its action keeps the 1.3 icon for the
  menus and the command search.
- Sizes are `uiIconSize(n)` so that Icon size scales them: **30** on the
  Floating toolbar panel's buttons (`kMacIconSize`) and **32** on the
  Docked toolbar's (`kIconSize`), **24** in the timeline's 28 cell,
  **18** in the top bar and the card headers' small buttons, **16** in
  rows, chips and pills, **14** for marks inside a control (a ˅, a ×).
- A toolbar button is its icon with 3 px around it (`macButtonSize`,
  `classicButtonSize`: 36 and 38 px); other buttons keep 5 px around their
  icon (the top bar's). An icon never touches its button's edge.
- **The close mark** (mitcad#2182): a button that closes or dismisses
  what it stands in (a card, the message band, a row) shows the shared
  close mark `dismiss` (`app/icons/dismiss.svg`, a thin × in the outline
  role), never a text glyph (×, ✕): 16 at a row's button, on the cards'
  flat small button (`setFlatCardButton`, 24 × 24, its hover and pressed
  tints), centred vertically in its row. `close` is Close Design's
  document, not this mark. The Docked panels' title buttons draw the same
  × themselves (`TitleButton`).
- **A body's kind** (mitcad#4534, GitHub mitcad/Mitcad#1472): a body's
  row (the Browser's Bodies folder, its folders, construction and
  selection sets) shows what the body is made of, by the `bodies` query's
  `kind`: `body` (the blue cube) for a solid, `surface-body` (one curved
  sheet without thickness) for a surface body, `mesh-body` (a lump of
  flat triangles) for a mesh body, in the cube's blues and outline, told
  apart with the colours muted (`app/tests/browser_body_kind_icons.cpp`).
  Where a row means a body in general (the Bodies folder, Body Cycle, the
  Parameters dialog's body heading, the Configuration bindings page) it
  keeps `body`.
- **The faces on the dark theme** (mitcad#5604): the faces keep the
  light theme's order of contrast with the outline. The top face
  (`TopFace`, #c9ddf6), white on light, is on dark the faint tint of the
  hollow fill (#f0f6ff at 10 %), nearest the backdrop; the pale surface,
  the side face and the far side come nearer the light outline in that
  order. Flat shapes seen from the front (a screen, a window, a speech
  bubble, a page) use the top face's fill, so the outline and the marks
  over it (the action's blue, a graph, a bubble's dots) keep at least
  3:1 against it on the dark surfaces, and a solid keeps its depth from
  its side faces (`app/tests/dark_icon_fill.cpp`).

## 12. The top bar

One flat bar across the window, 36 px high (`kFloatingRowHeight`),
controls 30 px high, 12 px between its groups and at its ends. Nothing is
painted behind it but the window; its groups are pills of the card
radius only where they are a pair or a menu.

From the left: **one left group** (mitcad#2129), then the open
documents' tabs and their list button ˅; at the right Boost development (while shown), the
Discord pill (mitcad#2123, mitcad#2159: Discord's mark on its blurple
and a ×, as high as the Boost pill; while shown, whether Boost is or
not), the
project and assistant indicators (compact icon buttons with a ˅, their
text in the tooltip), the chat, Preferences, ? (Help) and the version.

**The bar's caret ˅** (mitcad#5008) is one mark, drawn by one helper
(`app/framework/CompactCaret.hpp`), never a character of the font: a thin
˅ 6 × 3 px, a 1.5 px round pen in the window text at alpha 190 (90 on a
disabled button), no fill. The compact indicators draw it in a 12 px room
after their icon, the open designs' list button at its middle. A new
button of the bar that shows a ˅ draws it the same way.

**The left group** is the quick-access group (`QuickAccessGroup::
setTopBar`), flat on the bar, its buttons the command buttons' size and
2 px apart, a hairline after Home and before its add button:

- **Fixed:** ☰ (the menus) and Home. They are always shown, never fold
  and have no remove entry; their right-click gives the group's menu.
- **Default items**, in this order: File ˅ (the File menu, a text button),
  New Design, Open, Save, Design Properties, Print, Undo, Redo. Each can
  be removed (Remove from Quick Access in its right-click menu, or its
  check cleared in the add button's menu) and added back, which puts it
  at its default place again. Print shows only while something prints (a
  drawing or the rendered view), as in the File menu.
- **Added commands** (Add to Quick Access from a toolbar button or a
  command search result, or a check in the add button's menu) follow the
  default items in the order added.
- **The add button** (⋮) at the group's end: the File Menu check, the File,
  Edit, View and Tools menus' commands as checks, Reset to Default and
  Hide Quick-Access Toolbar. Hiding hides only the added commands: ☰,
  Home and the default items stay.
- **Narrow windows:** the items fold from the group's end into the add
  button's menu, first in it; the document tabs and their ˅ keep their
  room.
- What the bar shows itself (Preferences) is never a button of the group
  as well.

The Docked layout has the same top bar on Windows and Linux (mitcad#2082):
the same class (`TitleBar`), controls, order, flatness and fonts, at the
window's top above the toolbar panel and the docks, with the window's
own title bar as in the Floating layout, the same left group. Neither
layout has a menu bar row there: ☰ holds the menus, File and ? drop from
the bar (File from the ☰ while the user removed File ˅), and the
menus' keys open them from it. The two layouts differ only in cards
(Floating) against docks (Docked) and in the toolbar panel spanning the
window (Docked) instead of floating between the view's margins. Where
the system shows the menu bar (macOS) the Docked layout keeps its own
toolbar without this bar: Undo, Redo, the quick-access group, Boost
development, the Discord button and the command search at its tab row's
right end.

A document tab in the top bar is as wide as its name in the wider of the
two weights it is drawn in (Regular, and DemiBold on the shown design's
tab), so it keeps its width when it is shown, plus its × and padding, up
to 240 px for the name: a short name ("Untitled", "Bracket") is always
whole, only a longer one is elided in the middle (mitcad#2060,
mitcad#2082). The row narrows the tabs to their elided names only when it
has no room for them. The tab measures its name again whenever the name,
the font, the theme or the bar's place changes (the first design opened
in a window, the bar moved into the top bar), and the row gives it that
width: a tab never keeps a width taken in an earlier font or style
(mitcad#5570).

**The open designs' list button** (mitcad#4515): a button with the
indicators' caret ˅ (mitcad#5008, "The bar's caret" above), as high and
as wide as the row's text buttons, right after the last tab, shown
whenever two or more designs share the window, not only when the tabs
overflow. Its width is its own, taken before the tabs are laid out: it
never leaves the row, also at the narrowest window. Where even the
narrowed tabs do not fit, the first ones leave the bar (no scroll
arrows) while the shown design's tab stays in sight; the ˅ lists every
design. Its list (also **Window › Open Designs…**) is a pop-up under the
button, its right edge at the button's: a search field that takes the
keyboard, then the window's designs in tab order, one line each (a ✓ on
the shown one, the color dot, the name, • while edited, the folder of a
design whose name another one has too, in the quieter text), a hairline,
and the other windows' designs under each window's name in the quieter
DemiBold. The selected line has the chosen tab's look (a block of the
accent, its text in `AccentText`), a hovered one `HoverFill`. Next
Design's list (held Ctrl+Tab) is the same pop-up without the search
field, centered on the window.

**The active design's tab** has the chosen tab's look, as the toolbar
panel's shown tab (mitcad#2426): a block of the accent (`accentColor`) of
the control radius, its name in DemiBold and its × in the color for text
on the accent (`AccentText`) — white on the light theme's blue, dark on
the dark theme's lighter blue. The other tabs are flat on the bar, their
names in the quieter text, a hovered one on `HoverFill`. Never a faint
tint of the text for the active tab: beside the hover fill it did not
tell which design is active, in either theme.

**The tabs stay usable** whatever the shown design's state (mitcad#3411):
a design that takes no input for a while (one lent to Edit in Place)
disables its content, never the row's document tabs and their ×, and
its notice offers the way to where it is edited (**Show holder.mitcad**).

## 13. The toolbar panel

Under the top bar, across the view between the view margins (the
Docked layout: across the window, above the docks, as far from the
window's sides and from the bar as the Floating layout has it from the
view's), the same height in every workspace (logged `Ribbon panel height DESIGN: N`, equal
for Design, Make, Render and Drawing), unless the user hid it.

**Hidden** (View › Toolbar Panel, `Ctrl+F1`; mitcad#2426): in either
layout the panel goes and the view takes its height (Floating: the cards
and the view's free area move up under the top bar; Docked: the view and
the docks). The top bar stays. One setting for every window, new ones
too, kept between starts. While hidden, the pointer resting about 300 ms
on a band 4 px high under the top bar shows the panel **over** the view at
its usual place: nothing under it moves (Floating: over the cards; Docked:
over the view's top, on the window's color). It goes again once the
pointer has left it and no menu, pop-up, dialog or command panel opened
from it is open; a held mouse button (a drag of the view across the edge)
shows nothing. A command started from it keeps it while its command panel
is open (mitcad#2472); the panel then takes its room as when shown (the
cards and the docks below it), because over them it would cover the top
of that command panel, and gives it back when it goes after the command
ended. A command started otherwise (its key, the command search) while
the panel is hidden neither shows nor keeps it.
The way back is always there: the View entry, the key, the edge; the
first hide says it once (Information, in the message band or the status
bar). The Start page hides the panel in either case; leaving it gives the
user's state back. The panel is never moved to another edge of the window
or floated (declined on GitHub mitcad/Mitcad#571).

The workspaces: **Design** (the
Solid, Surface, Mesh, Sheet Parts, Assembly, Build and Manage tabs), **Make** (a tab per
manufacturing method: 3D Print, Laser and CNC; its entry in the list
reads "3D Print · Laser · CNC"), **Render** (its stages) and
**Drawing** (an open drawing's tab). A model workspace opens on the tab
shown last in it, at first on its first tab.

- **The workspace block** at its left: a block of its own (card material,
  card radius, no accent line), about 84 px wide: the workspace's icon,
  its name, "Workspace ˅" under it; one line where the panel is only its
  tab row. 8 px to the card beside it. Over the Start page (Home) the
  panel is hidden in either layout, the top bar's design tab leading
  back. The macOS Docked toolbar (no top bar) has the same block at its
  left, as high as the tab row and the groups' row together; its tab row
  starts with the Start tab (it has no Home button) and over the Start
  page shows the tab row alone, or nothing while the designs' tabs show.
- **The card** beside it: its first row the workspace's tabs as plain
  names (the shown one on a filled accent rectangle of the control
  radius), the + of the tabs' menu, and at the row's right end the
  command search field; a hairline under the row.
  While a design is edited in place, the labeled **Finish Edit in Place**
  button (the secondary capsule, as high as the tabs) stands right before
  the search field (mitcad#3617; the macOS Docked toolbar's tab row the
  same); it is the command's own and goes when the edit ends. Hidden with
  the panel, the other ways out stay: the message band's Finish, the root
  row's menu, the view's menu and Esc.
- **The orientation cube's corner** (Floating, mitcad#2872, mitcad#3093):
  by default the cube's whole corner (the cube, its house and arrows) is
  below the panel at the view's right edge, at every window size, and the
  panel is never cut. A tall card on the upper right starts below the
  cube, below the lowest its axis triad's ends and letters reach whichever
  way the view turns (mitcad#5669; the triad reaches below the corner's
  square, the X axis in the default view), so that no card covers them,
  and scrolls rather than push it toward the view's middle, as long
  as that leaves the card at least half its room from the panel down (in
  a shorter window the card goes up and the cube left of it). With
  **Compact view** on (chapter 7; Preferences › Display, beside the
  cube's settings, no size limit), the command search moves left in the
  tab row, a gap from the cube's corner, and the corner takes the panel's
  upper right corner beside the tabs: the card leaves that corner to the
  view from its top edge down and ends a gap left of the cube (its
  corners rounded, the hairline ending there), and clicks in the corner
  reach the cube; the cards on the upper right start below the cube and
  never push it into the view. When the tab row has no room for the
  search beside the cube, or the groups reach into the corner, nothing
  moves and the cube stays below the panel. Neither the groups nor the
  search fold or shrink to make room for the cube. The Docked layout
  keeps its cube in the view's corner in either case. Compact view's
  tooltip says where it acts (mitcad#3290): in the Floating layout that
  it moves Command Search and the cube when the tab row has room and the
  cube is at its default place, in a layout where it does nothing that
  only the Floating layout moves them; the check box stays available
  there, its setting kept for the Floating layout.
  **The free place** (mitcad#3347): the user can move the corner anywhere
  in the view, in both layouts, by its handle or with Space held (chapter
  3, "Space held over an overlay that can be moved"); a plain drag on the
  cube still orbits. The place is an anchor corner of the view's free area
  and an offset from it, kept once for the application; the default is
  the upper right with no offset, which is the place described above.
  Each layout resolves the place against the free area (Floating: below
  the rows, above the bottom cards, inside the right edge's panels) and
  the cards over the view: the corner is clamped inside and moved off any
  card it would overlap by the shortest way, and comes back to its place
  as soon as there is room; the cards never move for a moved corner. Only
  at the default place do the upper right cards start below the cube and
  does Compact view nest it; elsewhere the toolbar panel stays whole and
  the search stays at the tab row's end. While dragged, the corner snaps
  flush with an edge of the free area within 16 px (at the cube's size),
  into a corner within 16 px of two edges, and the snapped edges show as
  thin lines in the `Handle` role; Esc puts it back. **The handle** is a
  small glass capsule as the house is (the same glass, its six dots,
  `cube-grip`, in the names' color, the accent on hover), at the corner's
  lower right where no arrow is, scaled with the cube; it shows only while
  the pointer is over the corner, during a move and with focus, so the
  corner otherwise looks as before. A double-click on it, the cube menu's
  Reset Cube Position and Reset Position on Preferences › Display put the
  corner back at the default place. **From the keyboard** (mitcad#3453):
  Tab from the 3D view goes to the cube's Home button, then to the handle
  (shown while it has the keyboard, even with the pointer away), then on;
  both draw the accent's focus ring and take Tab focus only (a click
  leaves the keyboard where it was). On the focused handle the arrow keys
  move the corner one step of the snap distance (16 px at the cube's
  size) that way, kept in the free area and saved as a drop is; Delete or
  Backspace puts it back at the default place; these keys are the
  handle's, never a shortcut's (Delete deletes no selection there). Space
  on a focused Home button or handle is that button's, as on any focused
  control (chapter 3, "Space held over an overlay that can be moved").
  Any overlay the user can move gets the same: a handle in the Tab order
  after the overlay's own buttons, the arrow keys in steps of its snap
  distance, Delete or Backspace back to its default place. A small window
  the user can move over the design (Recent Commands, mitcad#3849) takes
  the same handle at the left of a header that looks like a panel's title
  row (mitcad#4104, GitHub mitcad/Mitcad#1413): the handle, the window's
  title in the panels' title font and color (`SectionTitle`; a drag on it
  moves the window as the handle does), then at the right its check boxes
  and the panels' Close button (`newPanelCloseButton`) at the right end.
  It keeps its place for its design window's session, may go onto
  another screen, and is fitted back onto the connected screens' work
  areas as the design window's place is. Its size does not follow what it
  shows: every section keeps its room (an empty one its "No … yet." line),
  the window is exactly as high as its sections, and no heading takes
  more height than its text. An icon grid in it marks the icon the keys
  are on with the focus frame around its cell, never with a selection bar
  under the icon.
  **Pan and Zoom** (mitcad#3794, GitHub mitcad/Mitcad#1307): the
  orientation cube's own drag controls, two glass capsules of the house's
  kind with MitCad's hand (`view-pan`) and magnifier (`view-zoom`), one
  above the other in the corner's lower left (below the left arrow, left
  of the down arrow), 22 px at 100 % and scaled with the cube, shown in
  face and oblique views, inside the corner's square, so the corner's
  footprint (its hover, clamping, the cards' clearance, Compact view's
  nest) holds them with nothing added. A left drag from one pans or zooms
  (up in, down out) in every mouse scheme; a click does nothing; the
  press is never a pick, an orbit or, with Space held, a move of the
  corner. Their tooltip and accessible name start with the Navigation
  page's own word (Pan, Zoom); the user-facing name of the cube is
  "orientation cube" (never another program's word for it). They take
  no keyboard focus: the keys pan and zoom with the view's own shortcuts.
  A drag control over the view follows this: a capsule in its overlay's
  glass, drawn by MitCad, its hit area scaled with the overlay.
  **Hidden** (mitcad#5428): **Show the orientation cube** on Preferences ›
  Display (on by default, beside Compact view; `view/orientationCube`)
  hides the whole corner in every window: the cube, the house, the arrows
  (the native ones too), Pan and Zoom and the handle, with no hover,
  press or Tab stop left there. A hidden corner takes no room: the upper
  right cards start below the rows as for a moved corner, Compact view
  does not nest it, and the overlays that keep clear of it (the version
  mark, the view's hints, the sketch overlay) use the corner. The cube's
  own menu offers no Hide, as a hidden overlay could not bring itself
  back: an overlay the user can hide is shown again from Preferences.
- **The groups' row** under it: the shown tab's groups side by side,
  divided by a one-pixel line in the groups' spacing; each group
  its buttons with a short label under each icon (Preferences › Display ›
  Toolbar labels: Icons only turns the labels off; the toolbar panel
  shows them by default in both layouts; a long name's short label is a
  word or two of the name itself, so that the button and the panel it
  opens say the same: *Split* for Split for Print Bed, not *Bed Split*,
  mitcad#2691; never a word that reads as another button's of the same
  tab, as *Notes* beside *Note* did, and whole under its icon, the
  group's name completing it where needed: *Filters* in the Select group,
  mitcad#5574) and its caption with ˅ under them, which opens
  the group's menu of all its commands. The buttons' icons are 30 px
  with 3 px around them and the thin outline ([Icons](#11-icons)); with
  Icons only the panel is lower than with labels, in every workspace and
  after a restart (mitcad#2092).
- **A tab's own content is groups too.** A workspace whose page is its
  own (the Render workspace's stage actions, mitcad#2013) builds it of
  the same parts (`Ribbon::createContentGroup`, `createContentButton`,
  `createContentSeparator`): icon buttons with their labels under them, a
  caption with ˅ under each group, the line between two groups, the
  groups' height. No plain text chips, no drop-down list and no free
  text in the row: a choice is an icon button with ˅ (its choices in its
  menu) or exclusive icon toggles (the chosen one checked), and a status
  is a group's caption (the Live group's "Live · 1717 × 1225 · 64/64"),
  as wide as its widest form so that nothing after it moves, its words in
  the caption's tooltip.
- **One height:** the tab row is as high as its tabs, the groups' row as
  high as the tallest group of any tab (`Ribbon::panelPageHeight`); a
  tab's own groups are that high as well.
- **Narrow windows:** the groups at the right collapse first (the first
  command's icon over the caption and ˅; with the labels shown, the
  command's label under its icon as on the row's buttons, mitcad#5503, so
  that no button of the row stands without one), then the last ones go
  into the » menu at the row's end.
- **Customize Toolbar:** each group's checkbox controls whether the toolbar
  shows the group. A hidden group takes no toolbar space and retains its
  button choices, pins and position. Its commands remain in command search.
  A visible group with no buttons still has a caption and menu. A submenu
  of several commands has its own **Show … button** checkbox before its
  commands: cleared, it has no toolbar button (neither split nor menu
  button) and stays in the group's menu; its commands' ticks keep the split
  button's choice for when it is shown again.
- **Buttons per group:** a group shows a button for each command where
  the tab has room and a few for the main commands where it has not, so
  that every tab fits a 1024 px window with labels; the rest are rows of
  the group's menu. The Make workspace's tabs are the pattern: every
  command of 3D Print's Slice, Printers and Prepare and of Laser's Export a
  button, CNC's groups one or two buttons each. The Assembly tab's
  Assemble group (mitcad#2859) has the room for nine buttons; the same
  group as a second place on the crowded Solid tab keeps three (New
  Component, Joint, Constraint). A wider group keeps every language's
  labels whole: a name too long under its icon gets a short label
  (`RibbonLabel`, translated in every catalog).
- **A tab's own groups first:** a workspace whose tabs share groups (the
  Make tabs' Materials, Annotate and Inspect) puts each tab's own groups
  first, the shared ones after them in the same order on every tab.

**Render in the Docked layout** opens from the workspace selector, as in
the Floating layout (mitcad#2082): the toolbar panel's on Windows and
Linux, the block at the macOS Docked toolbar's left. There is no Render
tab among Design's tabs in either layout (mitcad#2077 had one in the
Docked tab row before the selector came there).

- **The macOS Docked tabs in a narrow window** (mitcad#2079: the pill
  tabs of its tab row; the toolbar panel's narrow windows are above):
  each tab is its name with 8 px each side, as the title row's tabs. The
  row gives up room in this order:
  1. **Boost development shortens first**: when the tabs would not all fit
     beside its whole pill, it takes its compact form: the rocket and the
     × close together in its outlined pill (8 px before the rocket, 4
     between the rocket and the ×), its name and where it leads in the
     tooltip; the × still hides it. Its name is never cut, and the pill is
     never wider than the rocket and the × need. It takes its whole form
     back once every tab fits beside it. The Discord button after it
     (mitcad#2123) is its icon only, as compact as it gets: the row
     counts its width, and it neither shrinks nor squeezes the tabs.
  2. **Then the tabs fold**: the tabs at the row's right end go into a »
     right after the last tab in sight, and the + of the tabs' menu
     follows the » at the row's spacing, as it follows the last tab of a
     wide row (the tabs take only the room of the tabs in sight and the
     »; the rest is the row's free end). The »'s menu lists the folded
     tabs by name; the one chosen there is shown and comes into sight
     (another may fold for it). Start and the shown tab never fold, and
     the row never scrolls: every tab is in sight or in the »'s menu.

### The toolbar and the Tools menu

(The owner, 29.11.2026, mitcad#2774, refined in mitcad#2776.) **The
toolbar panel holds commands that start from the open design**,
including **managers that reach the user's libraries from the design**
(Edit Materials…, Printers…, Library Manager…): such a command works on
this design, picks for it from a library, or opens the user's libraries
on what the design uses. **Library sources and program-wide settings are
in the Tools menu** (and Preferences), not on the toolbar, because they
belong to the program and work with no design open; so is a command that
acts on a library rather than on the open design (Submit to Community
Library…).

- On the toolbar: Manage › Materials (**Edit Materials…**, **Edit
  Appearances…**), Manage › Libraries (**Components in This Design…**,
  **Publish to Library…**, **Library Manager…**), Manage › Share
  (**Publish Design to MitCad Cloud…**, **Web Viewer…**, **Update Web
  Viewer**: they publish the open design, mitcad#2777), 3D Print ›
  Printers (**Printers…**, **Processes…**), CNC › Setup (**Machines and
  Tools…**), Solid › Insert (**Insert from Library**), Assembly › Insert
  (**Insert from Library**, **Components in This Design…**, mitcad#2859).
  Tools › Libraries' **Insert from Library…** (Browse Components… until
  mitcad#4070) opens the same window as these buttons.
- In the Tools menu only: Tools › Libraries' **Submit to Community
  Library…**, **Material Library…**, **Printer
  Library…**, **Process Library…** and **Library Sources…**; **Tools ›
  Preferences…**, the shortcuts, the macros.
- A design-side command on the toolbar keeps its Tools menu entry when
  it has one (Components in This Design…, Publish to Library… and Library
  Manager… are in both, Manage › Share's three in File › Share too); an
  app-wide one does not get a toolbar button.

### Editing the toolbar

(The owner, 4.12.2026, mitcad#3396, GitHub #1005.) **The toolbar is
edited from the right-click menus of its buttons and group names, never
by a separate edit mode or by dragging the built-in buttons**, so that
nothing moves by accident:

- A group's name: **Move Group Left**, **Move Group Right**, **Show on
  Toolbar ▸**, **Reset This Group**, then the tab's **Customize
  Toolbar…** and **Reset Toolbar**.
- A button (a command's own button, a split button, a menu button or a
  pinned command's): **Move Button Left** and **Move Button Right**, the
  pair of the group's moves. Each is left out where the button has no
  neighbor that way (the first button has no Move Button Left, the last
  no Move Button Right), as nothing would happen; a pinned button folded
  out of sight is passed over. A split button moves as one unit, with
  every command of its submenu. The button's other entries follow (Pin
  to Toolbar, Remove from Toolbar, Move to Group…, …).
- An empty part of the toolbar panel (mitcad#5007, GitHub #1652): the tab
  row's free room (around the workspace selector and the command search),
  the page around and between the group cards, and a card's room that is
  no button or name open the tabs' menu of the tab shown, the same
  entries as the **+** after the last tab (the tabs with ticks, Customize
  Toolbar… and Reset Toolbar), in the Floating and the Docked layout. In
  the Docked layout a separator and the window's menu of its panels
  (Browser, Timeline, …) follow, so that the panels stay reachable from
  the toolbar; a dock's title row keeps the panels' menu alone. Controls
  with a menu of their own (the tabs, the buttons, the group names, the
  search field) keep theirs, and the workspace selector and the **+** open
  nothing on a right-click.
- A button's place in its group and the group's menu are separate: moving
  a button does not reorder the group's menu, which keeps the layout's
  order.
- A command moved or copied into another group (Move to Group…, Also Show
  in Group…), or pinned there, gets its button at the group's end; Move
  Button Left and Right then place it.
- What the user changes is kept in their layout layer, survives a
  restart, applies to every window and to both layouts (Floating and
  Docked), and Reset This Group (one group) and Reset Toolbar (the tab)
  take it back. A pinned button can still be dragged among the group's
  pinned buttons (mitcad#1084); a new way to change the toolbar is added
  to the right-click menus, not as a drag.

## 14. Cards

A card (`GlassCard`) floats over the view: card material, card radius,
a soft shadow. The left column's cards (Browser, Drawings, Render's
stage list) start at the view margin's left and one card gap under the
toolbar panel; the right column's (Render's settings) likewise at the
right.

**The left column** holds, from the top, the Projects, Configuration,
Published Parameters and Browser cards and, with Preferences › Display ›
Timeline: History list (mitcad#2427), the Timeline card under the
Browser's: titled Timeline, with its chevron, as wide as the Browser's
card, its content with the Browser card's margins. The cards share the
column's height; the boundary between two of them is dragged and the
split kept (`floating/leftSplit`). Docked, the same order is the docks of
the left area: the Timeline dock is split under the Browser's dock
(two fifths of the column at first), the separator between them dragged
and kept with the docks' arrangement. Back to Strip, the Timeline card or
dock returns to the bottom.

**The Command card's width** (mitcad#5423, Floating): at the upper right,
`commandPanelMinimumWidth()` wide at first (mitcad#1846), dragged wider by
its left edge, the edge toward the view, as the Chat card is
(mitcad#3197): the right edge stays, never narrower than that minimum, at
most two thirds of the view, and kept for the next start
(`floating/commandCardWidth`), as the Docked panel's dragged width is. One
width for every command's card.

**An inspection's rows** (mitcad#5423, `ResultRows`): a list of found
items (Interference's pairs) has a header line of bold column titles
above its rows; the column it sorts by is a flat button with an arrow,
down while the rows are largest first (the default), up while reversed;
a click reverses them, kept while the panel is open. A row whose item has
a place in the view draws it stronger while the pointer is over it, and a
click chooses the row (drawn in `HoverFill`, its items in the selection's
colours) until it is clicked again; the inputs keep their picks. What the
whole list can do (Isolate) is a plain button under the rows, never the
panel's default button.

**While the History list's marker is dragged** (mitcad#3799, Floating),
the left column's cards keep the places and sizes they had at the press:
the one exception to "as high as its content" below. The rollback adds
rows to the Browser or takes them away at each step; a card that followed
them would move the list under the pointer, and the next small move would
pick another boundary. The design, the Browser's rows and the list keep
updating (rows the Browser gains may lie below its card's edge until the
release), the list still scrolls at its edges, and the cards outside the
column are laid out as usual. When the drag ends (released inside or
outside the list, or taken by a modal dialog), the column is laid out once
for the contents as they are then. Docked, the docks keep their places
anyway.

- **One header per card**: its title (0.95, DemiBold) and at most a
  folding chevron and a small badge or button at its right. No second
  title inside it. A card that the user shows and hides (a tool card
  such as Published Parameters, mitcad#2203) may have two: a button that
  opens the card's full window (its command's icon, 18) and then the
  close mark last (16), both on the cards' flat 24 px button. Docked, its
  dock's title row has the same window button before the docks' own float
  and close buttons, and its content the card's margins (mitcad#2691).
- **A card that edits what a window shows shows it as the window does**
  (mitcad#2691, chapter 7's *One of each*): the Published Parameters card
  is the design's form, compact ([A parameter form](#a-parameter-form)),
  with the form's labels, choices' labels and widgets, not a list of its
  own of names and expressions.
- **Content** 8 px from the card's sides and bottom, 4 px under the
  header; the card is as high as its content and never higher than the
  room (no long empty area).
- **The selection card stays compact** (mitcad#4624, proposed for the
  maintainers to confirm): its totals are one line each after the items'
  blocks, without a heading of their own, and only for two or more picks
  that add up; the lines Preferences › Display › Selection card leaves out
  (Component, Body, Area, Volume, Mass, Material, Totals) are left out,
  never dimmed or shown empty; Mass and Material are off by default.
- **The selection card's step arrows** (mitcad#5212, proposed for the
  maintainers to confirm): Select Parent's up arrow over Select Child's
  down arrow, in a column right of the card's text whose top is the
  heading's row, on the cards' flat 24 px button with a 16 px icon
  (`select-parent`, `select-child`). They show while something is
  selected outside commands and keep no room otherwise; an arrow whose
  step cannot be made is dimmed, never hidden alone. The tooltip names the
  command and its wheel gesture.
- **The selection card's button rows** (Create, Component; mitcad#5574):
  icon tiles with the name whole under the icon, never elided. The tiles
  share the card's width; where it is too narrow for one row, they go on
  more rows, spread evenly (five as three and two), rather than cut a
  name.
- **Sections** are flat folding headings in sentence case; no framed
  group boxes (`RenderWorkspace::flattenSections` turns them into
  headings).
- **No horizontal scroll**: a card's content is as wide as the card; long
  names elide ([Lists and trees](#6-lists-and-trees) rule 5).
- **Several fields on one line** (mitcad#2421): fields side by side in a
  card or panel (a command panel's list of values, Fillet's Mid Radii)
  stay on one line only when every field shows a short value whole (seven
  digits) beside its own buttons. Otherwise each field goes on a line of
  its own under the row's name, its label in a column beside it, and
  where even that is too narrow under its label across the card
  (`ListLineLayout`). A field is never squeezed below that width, and its
  error or hint under it is as wide as the field and as high as its text.
  A list whose rows pair one thing with another (Table Pattern's row
  values, a column that sets a parameter, mitcad#2691) is one line per
  row, `[Column ▾] → [Parameter ▾] [×]`: no frame and no row name, the
  fields' labels their tooltips and accessible names, an arrow between
  them; never a framed box of rows per item.
- **Options are a tool card, not a dialog** (mitcad#2778): an inserted
  component's options (Edit Options, from the Browser's gear or Edit
  Options…) open as a command's panel, the options' form or choosers its
  content (no title of their own: the card's header names the command),
  OK and Cancel its buttons. What the card would keep is shown in the view
  while it is open (its preview), OK keeps it as one undo step and Cancel
  (Esc) takes it back. A command whose step depends on a component's
  options (Place Component) shows them on its own card, under its inputs,
  where they start from what was chosen before and change the preview at
  once without starting the step again. A modal dialog of options is not
  used.
- **A list that opens on hover is a card** (mitcad#4578: the Build
  mount cell's list): a list shown while the pointer rests on something
  (a timeline cell) has the tool cards' template, never a tooltip's or a
  framed window's look: a `GlassCard` (the cards' material, radius and
  shadow; with native glass a window of its own as the other cards), its
  title the card's one header, its content with the cards' margins, as
  wide as a command panel, its rows the Browser card's (at least 26 px,
  the row under the pointer a band of HoverFill at the rows' radius). It
  is over the window the thing hovered is in.
- **What an empty optional input gives** (mitcad#2691): an optional pick
  that has a default says the default while nothing is picked (*XY
  plane*, *Plane origin*), not *None*; *None* is for a choice that does
  nothing without a pick.
- **A choice of where the results go** (mitcad#3111: the **Placement** of
  Rectangular Pattern, Circular Pattern and Pattern on Path of Components):
  a drop-down in the command panel whose first choice, the default, is
  the command's own way, named by its rows (*Directions*, *Axis*, *Path*),
  and whose other choice takes the places from something already in the
  design (*Follow Pattern*). It shows only for the Pattern Type it applies
  to, right under that type's pick. The rows of the way not chosen hide,
  keeping their values for a switch back, and the pick of the chosen way
  (*Pattern to Follow*) shows in their place, its tooltip saying what it
  takes. Not a check box (it is not one option on or off), not tabs (the
  rows below it are one panel), and not a second Pattern Type (what is
  repeated stays the same).
- **A choice as a row of icon buttons** (`InputDef::withChoiceIcons`): a
  command panel's choice of **at most four options that are ways of
  working** is, by default, a row of icon buttons, not a drop-down
  (owner, mitcad#4784). Ways of working are what an icon can draw: where
  a thing starts or comes from, what a length runs to, which way it goes,
  what kind of hole is made and how deep it goes. Examples: Extrude's
  **Extent** (*Distance*, *To Object*, *All*, *To Next*; Extent 2 too),
  **Direction** (*One Side*, *Two Sides*, *Symmetric*) and **Start**
  (*Profile Plane*, *Offset*, *Object*), mitcad#4784; Mount Component's
  **Source** *In the design* / *From Library…* / *From Web…*, its
  **Profile Hole** and its **Depth**, mitcad#4533. Values stay drop-downs
  whatever their count: sizes, angles, standards, materials, named sides
  (a wall's *Side 1* / *Center* / *Side 2*, Weld sides, a Bend Table, a
  lid), and so does any choice of five or more options. An earlier,
  longer row of ways of working (Build's six Length modes, mitcad#427;
  Mount Component's six Profile Hole kinds) stays as it is. Each option
  has an icon of its own in `app/icons`, drawn by chapter 11, that says it
  at a glance on both themes. One button per option, the chosen one
  pressed, each button's tooltip its option's label (then the row's
  tooltip after a colon, with its "…" when it opens a window); no text
  beside the icons. The buttons sit in lines that wrap at the field's
  width (`IconFlowLayout`, mitcad#2990): the row stays beside its label
  while all its buttons fit there in one line, and goes under its label
  across the panel otherwise (mitcad#4845: Extrude's four Extent options
  went three beside the label and one alone under them in the 300 px
  Docked panel), where a row wider than the panel goes on in a second
  line instead of being cut (Gear's fourteen types). An option that
  opens a window (a library, the web browser) does its work and the row
  goes back to the option that stays chosen, so that the row always shows
  what the panel works on. Options that the state does not offer are
  hidden, never shown disabled: by `withChoiceOffered`, or by options that
  follow other inputs (`withChoices`: Extrude's Start has no *Object* for
  a body face or body edges, and shows it again for a sketch profile);
  when the chosen option is no longer offered, the command sets it back
  to the first one offered. A row keeps Right-click › Make Default, as a
  drop-down does. The icon row stays the default; the one opt-in
  exception (mitcad#5705, GitHub mitcad/Mitcad#1787) is Preferences ›
  Display › *Use drop-down lists for Extrude options* (sentence case, as
  every check box in Preferences, chapter 2), off by default: with it on,
  the rows marked `withDropDownPreference()` (Extrude's Start, Direction,
  Extent and Extent 2) are drop-downs of the same options, chosen when
  the panel is made, for people who need to read the options' names. Such
  a drop-down shows the chosen option's name, is reached by Tab and named
  by its row's label for screen readers; a click on it leaves the
  keyboard where it was, as other drop-downs in a panel do. The options,
  their translated labels, the options offered (`withChoices`), Make
  Default and the tooltips stay the same; no other choice follows the
  setting.
  In both themes, at every Text size and Icon size and in the
  narrowest Docked panel or Floating card (mitcad#5716), such a
  drop-down shows its option whole in the theme's text color (no color
  of its own, chapter 4), beside its label while its longest option fits
  there and under it otherwise, as an icon row goes, never over the next
  row and never making the panel wider.
- **Tool buttons in a panel** (mitcad#5543): a group of icon buttons that
  each run a tool (the drawing panel's layer tools, its Quick Select and
  Select Objects above New Entities) sits packed to the left, the room after it empty, in
  lines that wrap at the panel's width only where the buttons do not all
  fit in one (`FlowLayout`): never a fixed count to a row, never spread
  across the panel, and never wider than the panel, so that it gives no
  sideways scroll bar.
- **A value field too narrow for its text** (an expression's long name,
  `connector_clearance`) ends it in "…" while it does not have the
  keyboard, and has its whole text in its tooltip, before what the field
  is (mitcad#2691); the value it gives stays under it. Typed in, it scrolls
  its text as any field.
- **An empty field says what empty means** where that is not nothing
  (mitcad#2691): its placeholder, short enough to show whole in a narrow
  panel (*None (click a dot)*, the rest in the tooltip), or *Auto (…)*
  where the model works the value out.
- **A value beside its label** (mitcad#2688): a command panel's value
  field stays beside its label only while it shows an ordinary value with
  its unit whole (`000.00 mm`) beside its own buttons (the step buttons,
  fx, a shown mark); otherwise it goes under its label across the panel
  (`ReadableFieldBox`). The panel is not made wider for it. A value it
  holds that is wider, such as a signed limit of -1234.56 mm, counts
  instead, up to `-0000.000 mm` (mitcad#2759; its digits measured as the
  font's widest digit, mitcad#2835): such a field goes under its label
  while it holds that value.
- **The drawing panel's rows** (the panel beside the sheet: a sheet's
  Drawing settings, a view's, an annotation's, mitcad#5501) keep their
  values whole at any width the panel has, its least 230 px too: a
  drop-down stays beside its label only while its longest choice fits
  there, and a value's text only while its whole line fits; otherwise it
  goes under its label across the panel. The panel is not made wider for
  it. The label column is at most 45 % of the panel's form and 220 px,
  as a parameter form's: a longer label wraps its words at that width
  (*Center Line Reach (mm)*, *New Sections Only Along the Line* beside
  its check box), so that the fields keep their room beside the labels
  and the panel does not grow past its window with every drop-down under
  its label. A value's text wider than the whole panel wraps its words
  too; nothing in the panel is elided. The workspace
  logs what is still narrower than its whole text or longest choice
  (`Drawing panel cut values: none` when nothing is).
- **Tabs in a narrow card** (mitcad#2083): a row of tabs in a card or
  panel (the pages it shows, or what its list lists) stays tabs only
  when every tab shows its whole name at the card's narrowest width (the
  Render cards' 240 px, a Docked panel's least width; Floating's cards
  are wider). Otherwise the choice is a drop-down as wide as the card,
  its entries the whole names (the Appearances panel's In Design,
  Library, Recent and Favorites): not chips (chapter 16), so that it
  stays apart from the filter chips under it and needs one row at any
  width. Filters that narrow the list are chips in rows that wrap at
  the card's width (the Appearances panel's Metal, Plastic, …). No tab
  is elided and no symbol stands for a name (★ for Favorites once did);
  the Render cards' check logs a cut tab as a cut field (Light's
  Environment | Lights is the list's choice there, not a tab row).
- **The Drawings card** stands in a column of its own: the drawing's bar
  and sheet start one card gap right of it, its top level with the
  drawing's bar (logged `Drawing column at x,y beside card x,y WxH`).
- **The Chat card in every workspace** (mitcad#3645): a workspace that
  shows only its own cards (a drawing, Render) still shows or hides the
  Chat card as Chat has it, at its one place on the right edge, never at
  another place and never over the workspace's controls: the drawing's
  bar, sheet and panel end one card gap left of it, Render's upper right
  card stands left of it. When the Render cards cannot fit side by side
  with Chat, Settings stacks below the stage list, with both panels
  scrolling in their own cards (mitcad#3692). Chat keeps its right edge
  and yields width if the stacked cards need it. At narrower widths it
  takes the row below Settings. The Chat button's check
  follows the card's visibility through workspace switches. The Docked layout
  likewise keeps the Chat dock where the workspace hides the model's docks.
- **An opt-in card** (mitcad#2322, the Start page's MitCad Cloud card): a
  feature that contacts a service is off until the person turns it on.
  Its card, in the right column of the Start page under Resources, says
  in a few rows with 16 px icons what it brings, in one dim line that
  nothing is contacted until it is turned on and where it is turned off
  again (Preferences), has one primary button that turns it on, and under
  it a small dim line that turning it on accepts the service's terms,
  with links to the terms and the privacy notice. The click is the
  acceptance: no tick box and no second confirmation. Once on, the card
  shows its state as a word with the success dot (never the color alone)
  and the account, with what the person has there at a glance: the storage
  as a thin bar with its words, a link to their reports with the number of
  new replies; the projects themselves are in the page's groups, not
  behind an Open button on the card. The same card material,
  header and rows as Resources, no decorative picture; where the window is
  too low for the column, the rows are left out first. Where it is still
  too low, the Resources card's rows show their titles alone, each line in
  its row's tooltip (mitcad#5502): the page never scrolls for a column
  that can be made to fit.
- **An activity feed on a card** (mitcad#2347, the MitCad Cloud card's
  Activity): a section heading (sentence case, small, DemiBold, dim) with
  the number of unread entries beside it as a small pill in the
  information badge's colors (its words, *3 unread*, in the tooltip and for
  the screen reader) and a *Show All* link at the heading's right; under it
  the newest few entries (five at most), one line each with a 16 px icon
  for the entry's kind and a sentence in words that names who and what
  (*Ben Example starred Cable clip*), never an id; unread ones in bold
  until the feed is read again; the entry's longer text in the tooltip. A
  row is a link: the whole row is clickable with the hover tint of the
  page's rows and opens the entry's own page. Entries count as read once
  shown a moment, not when the page only flashes by; the feed is read only
  while the page shows, and not at all while its service is off.
- **A service's gallery in a page's column** (mitcad#2335, the Start
  page's Community row): the row that leads to it shows only while the
  service is turned on, and nothing is fetched before the row is chosen.
  Its items are cards in the style of the column's other cards (the
  picture box, the bold title, the license on the accent's pill where the
  designs have their type, dim lines with 16 px icons); its categories
  are filter chips (All first) in rows that wrap; the column's own search
  field searches it while it is shown, after a short pause in the typing.
  An item's tags (mitcad#2386) are small pills on its card, in the look of
  the project card's tags (the hover fill, an 8 px radius, the small
  font; the accent's tint under the pointer), as many as the card's width
  and the lines left down to its picture's bottom edge hold (the cards of a
  row stay as high), in their order: a click on one narrows the gallery to
  it and does not open the item. A tag is never dropped without a word:
  the ones with no room are behind a "+N" pill in the same look after the
  last one shown (mitcad#2484), its tooltip naming them; its click opens
  the item's details, where every tag is a button. A tag chosen is a checked chip after the categories with its ×
  after the word; a click takes it away. In the item's details its tags
  are the same pills as buttons, which go back to the gallery narrowed.
  An item's details replace the cards in place, with a breadcrumb back
  and one primary button for the action the item exists for; an action
  that needs more (an account) puts Sign In… in its place with one dim
  line why, and an action the item does not allow is not shown, its
  reason in that line. A failed call is a quiet line with the warning
  icon and Retry in the column, never a dialog, in words without ids or
  addresses.
- **A service's gallery in a picker window of its own** (mitcad#2360,
  Insert from Community; a tab of Browse Components until mitcad#4070):
  a window titled as its command, never a tab of a window that lists
  other kinds of things (library components stay in Insert from
  Library). Its command is offered only while the service is turned on,
  and the window asks nothing of the service until it is shown. It has
  a picker window's layout: the filters above the results (the search
  field, a category choice with All first, and a check box for what is
  hidden by default, such as Show drafts), the results as tiles with
  their pictures, the details beside them, and one primary button, whose
  text follows what the chosen item allows (Insert, or Sign In… when an
  account is needed), disabled with its reason in a dim line under the
  details when the item allows nothing. An item that is not final (a
  draft) says so on its tile and in its details in words. A failed call
  is a quiet line under the results, in words, never a dialog.
- **Grouped navigation with per-group add rows** (mitcad#2336, the Start
  page's project groups): a page's navigation column that lists things
  by where they live has one group per place, each with a header in the
  section headings' style (sentence case, small, DemiBold, dim: *My public
  projects*), a fold arrow before it (the folded state remembered), and at
  its right only one short piece of state: the storage of the place that
  holds the quota (*1.2 of 5 GB*, the warning color and the warning icon
  near the limit, its tooltip in words), or the number of rows while
  folded. A group shows only while its place exists for the account (a
  service turned on, a paid plan, a membership); its rows have **one icon
  each** saying where the thing lives, never a second badge (the group's
  name says what the icon does not: public or private). A row nested in a
  folder takes one tree step (16 px) a level. Each group ends with its own
  add row in Title Case with an ellipsis (*Add Project…*, *New Public
  Project…*), the `add` icon in the rows' place; an opened folder has an
  add row of its own that adds into it. No global add row serves every
  group. Renaming and a new folder edit the name in place (Enter keeps,
  Escape gives up); a refusal is asked again in place, its reason in the
  error color under the name, never a dialog. Moves within a group are
  drag and drop (the target outlined in the drop color) and the menu;
  between groups only the menu. The last move or rename is undone from its
  notice at the top of the content column (its words, **Undo**, the close
  mark); a failure is that notice in the error color, in words.
- **The add card** (mitcad#2336): an add row opens a card in the content
  column, not a dialog, set up for what that group makes: its title is the
  add row's text without the ellipsis, one dim line says where it goes
  (*In MitCad Cloud, My public projects*), and only that group's fields
  follow (labels above fields, in sentence case). Several ways of adding
  are tiles side by side (an icon, a bold title, one dim line under it),
  the chosen one in the accent's outline. A field checked as it is typed
  says what it found in one line under it (✓ and the words). The first
  field has the keyboard, Enter makes it, Cancel returns the column to
  what it showed; the primary button is the verb of the way (Create,
  Clone, Open). The dialog with every option stays reachable from the card
  (More Options…). The card holds still: switching between its ways or a
  check or refusal appearing moves no row and no button. A line under a
  field for its check or refusal keeps its room while it is empty, and a
  way with fewer fields leaves the others' room empty rather than pulling
  the buttons up. A choice of where something goes names its top level
  by the group's own name, never a word such as "the top". A card that
  opens lower than the page (a publish or move form in a low window) is
  brought into sight: the page scrolls just far enough to show its title
  and its buttons, the buttons first where the card is higher than the
  page, and again when a row shown above the buttons moves them
  (mitcad#3060); a page the user scrolled stays until then.
- **The project card** (mitcad#2363, mitcad#2387): a cloud project's view
  starts with one card under its breadcrumb that manages the project: its
  name (bold) with its license and Public or Private as dim words, then a
  row per detail, each with its own pencil (the `edit` icon, a flat tool
  button at the row's end): the tags as quiet chips (the hover fill, fully
  rounded), the description as dim text. A pencil turns its row into a
  field in place, never a dialog: a one-line field keeps on Enter, a text
  field on Save or Ctrl+Enter (Enter is a new line there); Escape or
  Cancel gives up; a refusal is in the error color under the field. The
  state is one dim line (*Draft*, *Published 24 Nov 2026*) with its link
  (**View in Community**); the card's one action (**Publish…**) is at the
  name row's right and opens its fields in the card itself, labels above
  fields, Cancel and the verb (**Publish**) at the bottom right, and a dim
  line for what happens while it works (*Making the 3D view…*). A design
  card shows the design's tags as the same quiet chips after its type
  pill (as many as fit), and its menu's **Tags…** edits them in place on
  the card over that row.

## 15. The bottom bar

One bottom bar in every workspace: Design's timeline, Render's Shots bar.
With the History list (mitcad#2427) Design has none: the timeline is a
card or dock of the left column (chapter 14).
Both are one-row bars between the view margins, as high as the timeline
(its strip, its scroll bar while the features do not fit), with the bar
margins (16 px at the sides, 4 above and below) and the card radius. The
label, chips and buttons sit in one row on the bar's center line. Their
places in the log (`Floating cards: … timelineDock x,y WxH`,
`renderBarPanel x,y WxH`) are equal in the same window.

**The Timeline hidden** (View › Panels › Timeline, `Alt+Shift+T`, Option+Shift+T
on macOS; mitcad#3663, GitHub mitcad/Mitcad#1238): the same pattern as the
toolbar panel's ([chapter 13](#13-the-toolbar-panel)) at the other edge. In
either layout the Timeline goes and the view takes its room (Docked: the
view grows; Floating: the message band, the navigation bar and the left
column's bottom move down). One setting for every window, new ones too,
kept between starts; shown at first. While it is hidden as the strip at
the bottom (not the History list, not in a window of its own), the pointer
resting about 300 ms on a band 4 px high at the view's bottom edge shows
the strip **over** the view at its usual place: nothing under it moves
(Floating: over the message band and the navigation bar, which are usable
again once it goes; Docked: over the view's bottom, on the window's color).
It goes again once the pointer has left it and no menu, pop-up, search
field or drag of a feature or the marker opened from it is in use; a held
mouse button shows nothing; a command started from it (a feature edited)
keeps it while its command panel is open. The way back is always there:
the View entry, the key, the edge; the first hide says it once
(Information), naming the edge only where it shows the strip. Search
Timeline shows a hidden Timeline for good.

**The Timeline in a window of its own** (View › Panels › Timeline in
Separate Window): a normal window with the system's title bar and borders
that the system moves, resizes, maximizes and tiles on any display, as the
Docked layout's floating panels (mitcad#3259). In the Docked layout, drag
the Timeline's left title strip out to float it. The strip becomes a row
above the Timeline with the design's dot and name. The Float button puts
it back in its dock and restores the strip (mitcad#4502). Floating:
dragging the strip by its edge (the bar's margins, not the
timeline, whose drags move features and the marker) out of its place, or
the entry; a strip at the window's left holds the entry's button, which
puts it back at the bottom. It is never hidden at the edge: it stays until
View › Panels › Timeline hides it or its close button closes it (the same
choice). Its place is kept between starts (Floating: in the first window
of a start, on a connected display, moved onto the design window's display
when its own is gone; Docked: with the docks' arrangement, back in its dock
when its display is gone, as every floating panel). Restore Default Layout
shows it at the bottom again.

## 16. Buttons, pills, chips and toggles

- **Primary** (`CapsuleButton` prominent): accent fill, `AccentText`
  label (`accentTextColor`, never the palette's highlighted text, which
  the platform keeps white); one per card or dialog, for the action the
  task ends with. A dialog's push button is primary when
  `mac::styleDialogButtons` marks it (`markPrimaryButton`, on every
  platform, also where Return does not press it), else when it is the
  default button; under Qt's portable style `IconSizeStyle` draws it with
  the accent fill (mitcad#2727).
- **Secondary** (`CapsuleButton`): a hairline outline and a faint gray
  fill, `Text` label.
- **Accept and cancel pairs** (a command panel's OK and Cancel, the
  Sketch Palette's Finish Sketch and Cancel Sketch, mitcad#2225): in a
  `QDialogButtonBox` with the accept and reject roles, so that their order
  is the platform's (OK first on Windows and KDE, Cancel first on macOS
  and GNOME); the accept is the primary button, the cancel a secondary.
  Both are text only: no platform icon on a standard button (OK, Cancel,
  Apply, Close, Yes, No), as Qt's GTK platform theme would give its red
  cross and green check; `IconSizeStyle` answers
  `SH_DialogButtonBox_ButtonsHaveIcons` with 0 for every dialog and
  message box (mitcad#5569). A panel lays the pair out by this rule, never as rows of its own in a
  form or in an order of its own. The sketch's pair, whose cancel takes
  back a whole sketch edit, keeps the *Kept apart* space of chapter 8
  between the two (mitcad#4622), still in one row in the same order.
- **No Apply on a command panel** (the maintainers, 2.12.2026,
  mitcad#3027): a command panel has OK and Cancel only (Close alone where
  it only shows something), never an Apply or another button that adds
  and keeps the panel open. Making several in a row is Shift-click on OK:
  it adds the feature as OK does and starts the same command again with
  the settings just used (`CommandDef::okAgain`, mitcad#2670; OK's tooltip
  says so). A command whose accept itself places one more and stays open
  (Place, `CommandDef::repeats`) names its accept by what it does and its
  cancel Close; it adds no third button.
- **OK and Cancel in their place** (the maintainers, 2.12.2026,
  mitcad#3027): in every panel the pair is one row at the bottom, under
  the content, at its right end. The row follows the content's height (it
  moves down when a row or a message shows above it); it never changes
  its place otherwise: OK and Cancel do not swap places, split apart, have
  another button between them, stack as rows or sit elsewhere in the
  card.
- **Flat buttons** (toolbar, card headers, `setFlatCardButton`): nothing
  painted until hovered.
- **A button with variants in a grid of buttons** (mitcad#3202, the
  Sketch Palette's family buttons, `sketch::PaletteFamilyButton`): the
  grid's size, no split arrow taking width from the icon. A small filled
  triangle in the lower right corner (`ButtonText`, the accent while the
  pointer is on that corner) says it has a menu; the button runs the
  variant it shows, the corner opens the menu of variants on a click and
  on a rest of the pointer (about a third of a second, once until the
  pointer leaves the corner), a press held on the button opens it too.
  Tab reaches the button (a click does not take the focus) and Down, F4
  or the Menu key open the menu. A variant chosen there becomes the
  button's icon and action. The toolbar keeps its split buttons.
- **A grid of buttons with more commands than buttons** (mitcad#5482,
  the Sketch Palette's Create, Modify and Constraints,
  `sketch::PaletteMoreButton`): one more button, "…" (U+2026, drawn at
  the Icon size, its text for screen readers) with the family buttons'
  corner triangle, in the last column of the grid's last row, alone in
  the last column of a new row when that row is full; the grid's columns
  keep a button's width and the empty cells before it hold an empty
  widget each (a column without one gets no spacing or extra room), so
  it sits at the right end under the rows above in every layout. A click (or Tab, then Down, Alt+Down, F4, the Menu key, Space or
  Enter) opens a menu of the commands without a button, A to Z by their
  shown names in the UI language, each the command's text, icon, state,
  tooltip and shortcut; a variant a shown family button reaches is not
  repeated. Its tooltip says what it holds in words ("More Create
  commands"). No button when every command has one. The Ellipsis rule of
  [2. Text style](#2-text-style) is for labels and stays as it is.
- **A window's bottom row** (mitcad#2202, the Parameters window): one
  row on the window's margins, the shown tab's actions on the left and
  the closing button (OK) on the right; a tab's actions are hidden while
  another tab is shown, never offered for it.
- **A window that removes chosen items** (the owner, 15.12.2026,
  mitcad#5143, Optimize Design…): the items in sections, each with its
  total, every item a check box with its name and, where a size matters,
  its size at the right, dim. The bottom row says on its left what the
  checked items amount to (*Frees 24.3 MB*; *Nothing is checked.* with
  the action off), then the action's word as the primary button
  (**Remove**) and **Cancel**. What the user may well want to keep starts
  unchecked (Optimize Design: the user parameters and the tables), the
  rest checked. An item that can go only with others is checkable only
  while they are checked, and its tooltip names them. No confirmation
  when the action is one undo step (named after the command: *Optimize
  Design*); nothing to remove is a plain line and **Close** alone, no
  empty list. A size in such a list is kB or MB with one decimal
  (`QLocale::formattedDataSize`, SI units).
- **A window's tabs and their search** (mitcad#4492, the Parameters
  window): tabs the user works in by turns can be dragged into an order
  of their own, kept per user by the pages' own names (not their
  places), so that a page's actions, keys and search follow it. A search
  that is the window's, not one tab's, sits at the end of the tab row,
  there on every tab; it marks the title of every tab with a match in
  the search's color (`SearchMatch`), keeps the tab shown when it
  matches, else opens the first matching tab in the tabs' order and
  brings its first match into view, and leaves the keyboard in the
  field. No match leaves the tab shown; clearing the field takes the
  marks away and shows every row again. Each tab has its own Alt letter
  on Windows and Linux, unique together with the letters of its page.
- **Toggles**: a checked toggle has an accent outline, not a fill.
- **Icon tiles** (mitcad#2322, Send Feedback's kind and Attach,
  `report::ChoiceTile`): a choice of a few kinds, or a few things to
  include, shown as tiles in one row or in two columns: the icon (24 for
  a kind, 18 for a toggle), the name, and one dim line under it that
  says what it means (0.85, `TextSecondary`). A tile is a box of the
  control radius on the fields' colour (`Window`) with a `Line`
  hairline; under the pointer `HoverFill`. Checked, the accent's outline
  (1.5 px), never a filled accent: a kind also takes `HoverFill`, a
  toggle shows the accent's check mark at its right. Kinds are an
  exclusive group (the arrow keys move the choice, each name has its Alt
  key) and replace a drop-down of two to four entries that are worth
  explaining; the names of kinds are Title Case, a toggle's name sentence
  case like a check box. Where the form has more to show (Send Feedback
  to MitCad Cloud), the kinds go compact (the icon beside the name, no
  line) and the toggles keep only a line that says something new.
- **Choice tiles** (mitcad#427, mitcad#3104, a command panel's chosen
  component, material or appearance, `ChoiceTileButton`): the picture,
  the name and a dim line under it (0.85 of the tile's font, following it
  as Text size changes). The picture is 40 px for a component's picture
  and a line high (24 px) for a material's or an appearance's swatch,
  whose name must stay readable beside it. The name and its line wrap at
  their words and are never elided (no cut name with a tooltip): the
  tile's height follows its width, and its least width holds the longest
  word beside the picture, so that a narrow form puts the tile, with an
  fx beside it, under its label instead.
- **Step buttons** (mitcad#2327): a value field that steps (a command
  panel's, a sketch tool's, the sketch's dimension editor) has a small
  up and down arrow pair inside it at its right end, after its fx button
  and any mark, one trailing button wide (the line edit's icon size and
  6 px) and in the field's height, the up arrow above the down one. The
  arrows are filled triangles in the field's text colour (70 %, as the
  fx); a hovered half takes the hover tint and a pressed half the press
  tint ([States](#17-states)) of the control radius, never more than
  half its height; disabled (the field's text is an expression or a
  parameter's name) they take the palette's disabled text colour and no
  tint. They take no keyboard focus. A press held repeats only while
  that press lasts: a click is one step, and the repeats end with the
  release, also when a busy preview delays it or a dialog takes the
  mouse (mitcad#2873). A field narrow enough that its
  value would not show beside them (a slider's field, a field beside a
  reference, a sketch tool's field) is wider by their room
  (`ParameterField::stepButtonsRoom`). No step buttons in a table's
  cells or in the 3D view's value boxes, whose keys and wheel step them.
- **Chips** (Render's shots, choices in a row of a card or bar):
  secondary buttons in a row 4 px apart; the chosen one is checked. Not
  in the toolbar panel, whose choices are icon buttons (chapter 13).
- **Pills** in the top bar: a pill groups related buttons (Undo and
  Redo) or stands for a call (Boost development, outlined; the Discord
  pill, filled with Discord's blurple, mitcad#2159); not a frame around a
  single flat button. A call's pill has a × that hides it, each pill
  apart, and a check in Preferences › Display that shows it again.
- **Choice dots in the view** (`Manipulator::Kind::Toggle`): where a
  panel chooses among things that have no face or edge of their own to
  click (a pattern's copies, Boundary Fill's closed regions, mitcad#2149),
  a dot at each one in the view turns it on or off with a click, and a
  text field of the panel lists the chosen ones by number (`1, 3`), so
  that they can be typed too. The dots show as soon as there is something
  to choose, before any preview. Where a choice is needed and there is
  only one thing to choose (Boundary Fill's one closed region), it is
  chosen at once. The pieces a command makes before it keeps some (Split
  Body's Keep: Selected, mitcad#2504) are chosen the same way: their faces
  are not there to click before the command has made them, so a dot sits
  inside each piece, and the dots stay while the panel waits for the
  first click and shows no preview. Pieces that do have faces of their
  own, but leave the view once the preview keeps others (Split Body's
  Separate Pieces, mitcad#3208), are picked by a face first, with no
  preview while none is picked; from the first preview on, a dot in each
  piece adds or takes away a piece the faces can no longer reach, its
  number in a text field as above. A table's rows (Table Pattern's
  Suppressed, mitcad#2691) are chosen so too: a dot at each copy once the
  preview places them, and before that, also before any object is
  picked, at each row's place on the plane, read from the table.
- **A preview's pieces** (mitcad#2691, `CommandDef::previewTone`): a
  command that cuts a body into pieces (Split for Print Bed) draws the
  pieces in two alternating tones, the preview's blue (`PreviewAdd`) and
  `PreviewPiece`, so that two pieces side by side differ, and the parts
  that join them (pins) in `PreviewPart`. The tones tell things apart;
  they are no categories and need no legend.
- **Handles in the view** (`Manipulator`, the sketch's `SketchHandle`;
  mitcad#3895, GitHub mitcad/Mitcad#1195): a handle drawn in the 3D view or
  in the sketch is one a drag works, in the handles' color (`Handle`):
  an arrow drags its value, a ring turns its angle. A handle that cannot
  be dragged now is not drawn, not drawn faint or grey: an arrow seen
  end-on (Free Move's, until the view turns), a direction that moves no
  copy (a sketch pattern's with Quantity 1). A value that the command can
  drag in the view gets a working handle (Plane Along Path's Distance:
  an arrow along the plane's normal that slides the plane along the
  path), not a look-alike that takes no drag. A direction shown only so
  that it can be seen (a construction plane's normal, which Reverse
  Normal turns) is a marker, not a handle: a small arrow in ink, never in
  the handles' color, with a caption beside it that says what it is
  (**Plane normal**, a path's **Direction**), and it takes no press.
  A **plane handle** (`Manipulator::Kind::Plane`, mitcad#5529: Edit Form's
  Transform) is a small square between two arrows, in the color of the
  axis square to its plane, faintly filled, that a drag moves in that
  plane (both values at once). It follows the rules above: not drawn
  while its plane is seen edge-on, and it never takes a press that an
  arrow or a ring would take (only inside the square or right at its
  outline); it sits near the middle, so that the rings, seen at an angle,
  pass outside its middle, and clear of the arrows. A command that
  shows Free Move's arrows and rings together may add the three squares;
  a single arrow or ring gets none.

### A parameter form

The form panel (`ParameterForm`, mitcad#2691; the Form tab of Edit
Parameters, an inserted component's Edit Options card, Insert from
Library and Place Component's card) is laid out the same wherever it is
shown:

- **From the top:** the owner's leading rows (Insert from Library's
  *Version*, `ParameterForm::addLeadingRow`), the *Row* drop-down when the
  design has rows, the notice of the last edit under it, the form's problems, then the
  published parameters of no group and the sections. The notice and the
  problems take no room while empty. An automatic adjustment of the
  values is Information (the `InfoText` role, plain text), a refused edit
  an Error (*… is refused: …*, the error's text), the form's problems a
  Warning; each is a level of [Messages and severity](#3-messages-and-severity).
- **Under the fields** (mitcad#2691): the warnings of the configuration
  rules that apply (`warn`) as one Warning notice, in the warning's box
  (`WarningFill`) with its icon and *Warning:*, as wide as the form, a
  line per message, taking no room while there is none. The values are
  allowed: it is no refusal and stays until the values no longer warn.
  Each message is shown as a sentence ([Text style](#2-text-style) rule
  5): its first letter in capitals and a period at its end, whatever case
  the rule's author wrote it in; the logs and the `form` query keep it as
  written.
- **The field a warning is about** (its `warnings`, the rules whose
  condition names it) carries the warning's icon (16) at the end of its
  label, beside its control, and the messages as the label's and the
  control's tooltip (*Warning: …*); the box under the fields stays. Every
  label counts the icon's room (16 and a 4 px gap) at its end in the label
  column (within its 220 px), shown or not, so that a warning that comes
  cuts no label and nothing moves when it comes or goes.
- **A section** is a parameter group: a flat heading with its folding
  arrow, the group's icon (16, `uiIconSize`) and its label at the section
  heading's size, weight and color ([Typography](#10-typography)), as the
  designer wrote it; its help under the heading in `TextSecondary`,
  folded with it. A click on the arrow, the icon or the label folds it;
  the section starts as its group says and then stays as the user left it
  while the form is shown. The arrow is a fixed square (20), and a
  section's help, fields and subsections start where its icon (or its
  title, without one) starts, the arrow's width and the heading's 4 px in
  (mitcad#2691: the rows began left of the title they belong to); a
  subsection's rows that much further in. A section with a condition that
  is false is not shown.
- **A field row:** the label, the control, the reset button, the fx button
  (a form that offers it) and the help mark, on one center line, 8 px
  apart: the reset button beside the value it resets. The reset button and
  the help mark are their 16 px icon with 2 px around it, so that the 8 px
  is the gap the eye sees. A boolean's check
  box carries the label itself, and its label column stays empty, so that
  two texts never say the same. The buttons keep their room while they are
  hidden, so that every control ends at one x and nothing moves when a
  value overrides its formula.
- **The leading rows and *Row*** take the form's label column and the
  controls' column: their control ends where the fields' controls end,
  the room of the fields' reset, fx and help columns kept after it
  (mitcad#2691: they reached the form's right edge).
- **One label column for the whole form** (mitcad#2691): as wide as the
  longest label of any field (the owner's leading rows and *Row* too), at
  most 220 px (120 in the compact form), in a narrow form at most 45 % of
  its width ([A narrow form](#a-parameter-form) below says when); a
  section's labels are narrower by its rows' indentation, so that
  the controls of every section and depth start at one x. Hidden fields
  count: a field hidden or shown never moves the column.
- **A narrow form** (mitcad#2868: a tool card of 264 px): a row whose
  label is longer than the column may be, or whose control would not show
  its value whole in the room past the column (a field its text, a spin
  box its number and arrows, a drop-down its longest choice), puts its
  label above its control, 2 px over it, and the control takes the row's
  width; the column is then only as wide as the labels left on their lines
  need. A control's room counts at least its least width (64 px), so
  that a short value never takes the label's room (mitcad#5566: "W…"
  beside a spin box with room to spare). The decision is made once for
  a group of rows, laid out alike (mitcad#5566): the leading rows with
  *Preset* and *Row*, the fields of no group, and each section's own
  fields; never per row by a pixel or two. The column may first take its
  whole most (220 px, 120 compact), so that a room with space for every
  label and control (a dialog, a wide Docked card) stacks no row; it
  keeps to 45 % of the form's width instead where that leaves more rows
  on their lines. When a stacked row's value does not show whole even
  beside the row's buttons (a long choice in a narrow panel), every
  stacked row of the form has its reset, fx and help buttons on its
  label's line, at the row's end where the other rows have them, and its
  control takes the row's whole width. A value is never elided. A label
  is elided only as the last resort, where the row itself (less the
  buttons beside it, when they are above the control) is narrower than
  it, with its whole text first in its tooltip. *Preset* and *Row* and
  the leading rows do the same.
- **One width for every control:** the controls take the room between the
  label column and the buttons, whatever their kind and whatever they hold
  (a spin box, a drop-down, a field, a slider with its 90 px value field,
  the pictures at its left), so that a field hidden or shown, or a longer
  value, changes no other control's width (mitcad#2691: hiding a field
  narrowed the controls of another section). A control narrows to 64 px
  at least when the form does (a drop-down is not as wide as its longest
  choice at least); a slider keeps 96 px at least beside its value field's
  90 px (72 in the compact form), so that its handle has a way to go. Each control has the
  platform's normal size (`Qt::WA_MacNormalSize`): never the small or mini
  size a style picks by the room.
- **The controls** by the parameter's widget: a number's field with its
  value and unit (a bare number gets the unit), an integer's spin box (the
  platform's spin box arrows: it takes a whole number, no expression, so
  it is not a value field of chapter 16's step buttons), a slider with the
  value's field beside it (90 px), a check box, a drop-down of the choices'
  labels, the choices' pictures as checkable buttons (48, the label under
  each, four in a row). A field Enter or leaving it sends, Esc puts the
  value back; a slider sends when its handle is released or a key moves
  it; a check box, a choice, a picture and a spin box's arrow at once. On
  the Form tab each edit is one undo step; in Insert from Library an edit
  is tried in the form only and Insert keeps the values; in Edit Options
  (a tool card, mitcad#2778) an edit is tried in the form and then shown
  in the view as the card's preview, OK keeping it as one undo step and
  Cancel taking it back; on Place Component's card it changes what the
  preview places (below).
- **The help mark** (`help-mark`, 16): a flat button, the help as its
  tooltip and as the label's and the control's, shown at the mark when it
  is clicked (touch and the keyboard's reach). Not the information
  badge: help is no notice, and the mark has no status hue. Its disc is
  hollow (white on a light theme, a faint one on a dark theme under the
  light "?"), so that the "?" reads at least 3:1 on both.
- **The reset button** (`reset-formula`, 16, a turning arrow over an
  *f*, both in the icons' outline colour): a flat button shown only while
  the value overrides its formula, its tooltip *Back to the formula: …*;
  it takes the keyboard by Tab only, as the field before it keeps it on a
  click. Not in the accent (`Action`): a reset at rest is no chosen state
  ([Colors](#4-colors) rule 11).
- **A field driven by a formula** is read-only: a field read-only, any
  other control disabled, with *By formula: <expression>* as its tooltip;
  a state, drawn as the palette draws read-only and disabled controls.
- **A hidden field or section** (its condition false) takes no room.
- **Empty:** *No published parameters yet.* and where to publish them, in
  `TextSecondary` ([Lists and trees](#6-lists-and-trees): an empty list
  says how to fill it).
- **Width:** the form keeps a form's width, at most 560 px
  (`ParameterForm::kWidth`), at the left of whatever room its window gives
  it (the Form tab, Edit Options…, Insert from Library: the form does it,
  not each window), so that its fields stay near their labels; the Row
  drop-down and the warning box too. It scrolls up and down, never
  sideways, its scroll bar's room always kept, so that a field shown or
  hidden that makes the page scroll or not changes no control's width.
- **Compact** (`ParameterForm::setCompact`, the Published Parameters
  card): the same form, its rows 4 px apart and its label column at most
  120 px, for a narrow card. The card shows nothing of its own beside it
  (mitcad#2691, [Cards](#14-cards)), and is as wide as the form's whole
  row needs (its 250 px, or wider) with its margins and a scroll bar:
  it never clips the buttons' columns.
- **The fx button** (mitcad#2691; Edit Options… of an inserted
  component, not the Form tab): a flat button with *fx* (bold italic, as
  the command panel's fx toggle, `forms::fxButton`) after the reset button
  of each field that can be bound to the parent design's parameters,
  before the help mark; the other rows keep its room, so the controls line
  up. It takes the
  keyboard by Tab. A bound field shows its formula in a field of the one
  fx style (`BoundText` on `BoundFill`, the control radius) in place of
  the control, the fx button checked, its tooltip *Bound to …* (fx again
  unbinds); it is typed in with the parameter suggestions, and Enter or
  leaving it takes the formula. Clicking fx on a field that is not bound
  turns it into that field with the value selected, for a formula to be
  typed over it; left as it was, the control comes back. A constant typed
  there chooses the value; an empty field unbinds.
- **In a dialog that keeps its values at OK** (Insert from Library) **and
  on a tool card** (Edit Options, Place Component's options; mitcad#2778):
  no intro above the form (chapter 19: the scope says whom a change
  reaches, the fx buttons' tooltips what they do). On a tool card the form
  is compact (as the Published Parameters card's) and scrolls with the
  card's page as one, its OK and Cancel the panel's; nothing of it sizes
  the card. The card's own inputs above it (Place Component's Place On,
  Mount Frame, Rotate, Offset) share the form's label column and its
  controls' column (mitcad#5567): the column is as wide as the longest
  label of both, and the card's fields start where the form's controls
  start and end where they end, the room of the form's buttons kept after
  them (`CommandPanel::alignInputs`, `ParameterForm::controlsStart`); a
  field that does not fit there goes under its label as in any panel.
  Neither does a card show a text box above the form: Place Component's
  card before a pick shows none, the view's hint says where to click and
  what Enter does. Edit Options' scope, *Apply to* with *All N occurrences* and
  *Only Cable box:1* (radio buttons in one row, All first and chosen), is
  the form's first row (`ParameterForm::addLeadingRow`): its label in the
  form's label column, whole, the choices where the controls start
  ([Alignment](#18-alignment)), side by side while they fit and one under
  the other in a narrow card (a row of choices asks no more width than its
  widest choice, so its label is never cut; stacked, the row is as high as
  its choices and *Apply to* stands on the first one's line, as every
  leading row's label stands on its control's first line). The
  per-occurrence fields go under a section of their own at the form's
  end, its heading naming the occurrence they change, *This occurrence
  (Cable box:1)*; no note elsewhere says it, and a section they leave
  empty goes. Insert from Library shows the form in place of the size and
  the option choosers, in its details column, which scrolls as one page
  up and down (its parts from the top, the room left after them), so that
  a low dialog moves whole rows out of sight and never cuts one; the
  column is never narrower than its page needs. Its Version row is the
  form's first row (`ParameterForm::addLeadingRow`): *Version* written as
  the form's labels are (no colon), in the form's label column; without a
  form it goes back to the size's rows as *Version:*. Its Tab order goes from
  Version through the form's controls to Linked. At the dialog's smallest
  size its results show at least one whole tile, whatever the tiles'
  size. A refused try is the form's error notice, and the values go back.
- **A reused component** (Insert from Library, Place Component, Only
  this occurrence): when the design already has a component of the same
  source and values, the status line says that another occurrence of it
  was placed, information level, since no new component shows in the
  Browser.
- **Form Properties…** (mitcad#2691): a parameter's and a group's dialog
  in one order: what the form shows (Label, Help, Widget or a group's Icon
  and Starts collapsed, Visible when), what the value is (a parameter's
  Type, Formula, By formula), where it is (Published, a parameter's Per
  occurrence), then a choice's values or a group's order lists. Its fields
  share one column at most 400 px wide, each followed by the fx button
  (Visible when, Formula) or that button's room, so that every field ends
  at one x and a drop-down is as wide as a field. Rows keep their height in
  a taller dialog: the room left goes under the last row (or to a choice's
  values), and OK and Cancel stay at the bottom ([Alignment](#18-alignment)).
  A label is 12 px from its field.
  A choice that follows something says what that gives: *Automatic
  (Number)*, *Automatic (Check box)*, *As its group (published)*, *As its
  parent group (not published)*. An empty Visible when shows *Always
  shown*. A group's order lists show the labels the form shows, the names
  in their tooltips, each list with its Move Up and Move Down stacked
  beside it, enabled while a row that can move is selected; the list and
  its buttons end where the fields end, the list as high as its rows (six
  at most, more scroll) at the top of its row beside its label.
- **The Published column of Edit Parameters** (the ★): right after Name,
  so that it is in sight in a narrow window; its header is the favorite
  star in its yellow ([Colors](#4-colors) rule 2) with *Published: …* as
  its tooltip, its cells check boxes. The *Published* section at the top
  stays folded as the user folded it, for the design, for the session.

### A field's preference link

A command panel field or a Sketch Palette option whose value, or
starting value, a saved preference gives (mitcad#3246, GitHub
mitcad/Mitcad#857; `PreferenceLinkButton`, app/COMMANDS.md "A field's
preference link") has a settings button after it:

- **Look:** the `settings` icon at a row's size (16), a flat button (the
  cards' flat small button in Floating, `setFlatCardButton`), 4 px after
  the field on its line, vertically centred; never a text. A value
  field's minimum width counts it, so that the value stays whole beside
  it. Only a field a preference drives has one: an edit, which keeps its
  own values, and every other field none.
- **Words:** its tooltip's first line, which is also its accessible name,
  names the setting by the window, its page and the setting's own label
  as Preferences shows them (*Starting value: Preferences › General ›
  Extrude starts with*; *Settings* on macOS); *Starting value:* for a
  setting that gives the value a new feature or sketch starts with,
  *Current and starting value:* for one that also acts on what is open.
  The second line, also its accessible description, says when it applies
  in a sentence (*A new extrusion starts with it; an edit keeps its own.*).
- **Keys:** a Tab stop after its field (in a panel, in the panel's own Tab
  order); Space, Return and Enter press it, never the panel's OK.
- **What it does:** opens Preferences (Settings on macOS, raised where it
  is open on another page) on the setting's page and sub-tab, the setting
  in view, painted as a search match with its label and given the
  keyboard. The open command or sketch and its typed values stay as they
  are.

### A field's action button

A command panel drop-down or text field may have a button after it that
fills in fields from what the panel holds (`InputDef::withButtonEdit`;
mitcad#418's part picker beside a drop-down, mitcad#4503's *Suggest*
beside a custom thread's *Designation*):

- **Look:** a tool button with a short verb as its text (*Suggest*,
  *Calculate…*), 4 px after the field on its
  line; the field takes the rest of the row.
- **Words:** its tooltip names the action in full and says what it fills
  in (*Use Suggested Designation: a name from the basis, the major
  diameter and the pitch*).
- **State:** disabled while it has nothing to fill in
  (`withButtonEnabled`), never hidden for it.
- **What it does:** fills the fields once, as typed values (the panel
  evaluates and previews them); it never adds the feature, and the fields
  do not follow later changes of what it read.

### Command panels: the title row's Help and the rows' tooltips

Every command panel has a **Help** button (mitcad#4943, GitHub
mitcad/Mitcad#1648), in the Docked and the Floating layout and on every
platform alike:

- **Place:** the last button of the title row, at its right end, after
  the panel's other title row buttons (Edit Parameters, mitcad#564); the
  title keeps the rest of the row. It is in the title row also where the
  pick prompt shows under the title (`CommandDef::pickPromptAbove`).
- **Look:** a flat icon-only tool button (`commandHeader_help`) with the
  `help-mark` icon (a question mark in a circle, the icon of the parameter
  form's help), nothing painted until hovered, as the title row's other
  buttons; it takes no keyboard focus, which stays in the value fields.
- **Words:** its tooltip names what it opens: *Opens the User Guide at
  Router Edge in the web browser*, or *Opens the User Guide in the web
  browser* for a command the guide has no section of its own for.
- **What it opens:** the User Guide in the web browser at the command's
  section: the guide's heading for the command's id in
  `app/commands/GuideSections.cpp` (kept beside the commands; a command
  described inside a wider section names that section), as its anchor
  after the English guide's address (the translated guides have headings
  of their own and fall back to the English guide). A command not listed
  opens the guide's start in the interface language, as Help › User Guide
  does. The panel stays open.

**Every panel row has a tooltip** (`InputDef::tooltip`, mitcad#4943): a
short line, in the command's words, that says what the row takes or does
beyond its label: what is picked, what a value measures, what a choice's
options do, what an empty value means. The ctest `repo.panel-tooltips`
(`tools/panel-help/check-panel-tooltips.py`) lists the rows without one.
The exceptions: a Flip row (the panel's own *Flip the direction*), a
disclosure (*More*, whose label is what it does), an fx toggle (whose
label is its tooltip), an input picked in a window beside the panel
(`withWindowPick`, which has no row), an input never shown (its
`withVisible` always false), and a row whose label says it all,
marked with a
comment `// No tooltip: <why>` on the line above its call. An input a
helper function returns is not read there: the helper's callers give it
its tooltip. The section a
Help button opens is checked by the ctest `repo.guide-sections`: each
heading `GuideSections.cpp` names is a heading the guide has once.

### Presets of one's own in a dialog

A dialog whose settings have built-in presets may keep sets of them under
the user's own names (mitcad#4973: Design Policy's own presets):

- **Look:** one row under the built-in presets' buttons: a label and a
  list of the own presets (its first entry *Choose a preset*), then
  *Save as Preset…*, *Rename…* and *Delete*.
- **What it does:** choosing an entry sets the dialog's controls, as a
  built-in preset's button does; nothing changes until OK. Save as
  Preset… asks the name, and asks before it replaces the settings of a
  preset of that name. Rename… and Delete act on the chosen entry, only
  on the user's own (a project's stored preset can be applied, not
  changed); Delete asks first. A name the rules refuse (a built-in
  preset's) is said in a warning, and nothing is saved.
- **Where else:** wherever a preset is chosen (a preference's list, a
  question's buttons), the own presets follow the built-in ones by name.

### A project's shared section

A section of Project Settings that everyone in the project shares (the
web viewer, part numbering, the design policy) has *(saved as a version)*
in its title, writes each change at once (no OK) as a version, and puts a
refusal in the dialog's message line, the controls read back as the
project has them. A section whose every letter is taken by the dialog's
other controls has no mnemonics (13. Mnemonics), with a comment in the
code.

### A file's form in its save dialog

An export whose file can be written in more than one form of one format
(a DXF file's length unit, mitcad#1408; its DXF version, mitcad#5131)
offers the forms as the save dialog's file types, not as a dialog or a
panel of its own before or after it (`dialogSaveDxf`,
`dialogSaveDxfVersion`, `app/framework/Dialogs.cpp`):

- **Words:** each type names the format and the form, in the words the
  format's users know: *DXF drawing in millimeters (\*.dxf)*, *DXF R2018
  (\*.dxf)*. One form per type, one pattern (the format's extension).
- **Order and default:** the form the design or drawing already has
  first and chosen (the design's length unit; the drawing's own DXF
  version), then the rest in a fixed order (millimeters, centimeters,
  meters, inches, feet; the versions from the newest). Keeping the first writes the file as the
  export wrote it before the choice existed.
- **What the form leaves out:** a form that cannot hold all of what is
  written (an older DXF version without multileaders) writes the rest in
  a form it has or leaves it out, and the status line says how many were
  left out, in words; the list is in the log and the command's answer.
- **The log:** the choice is logged as *<dialog title> dialog: <what>
  <chosen> (<every one offered>)*, which the UI tests read.

## 17. States

| State | Look |
|---|---|
| Hover | on a button, tab or chip a translucent tint of the text color (about 8 %) of the control radius; on a row or a cell `HoverFill`, its text in its partner `Text` of the same theme, both chosen by the surface the row is drawn on (its first ancestor with an opaque window, never a translucent tint, whose mid gray reads as light; a box around such rows is painted, not a style sheet, which would fix the palettes under it; mitcad#4674); in the 3D view, the sketch and the drawings `Hover`. A button's hover ends when its menu closes with the pointer off the button (an entry chosen below it, mitcad#2061) |
| Pointed from the view | a command panel's row whose value the handle under the pointer in the 3D view drags (mitcad#3833): the row hover's `HoverFill` of the control radius behind the row's label and field, Qt and AppKit alike, while the pointer is on the arrow with no button held; the arrow's tooltip is the field's label as the panel shows it, one line. It never moves the keyboard focus, a field's text or selection, a folded section, the scroll position or the panel's size; a row not shown keeps its state and only the tooltip shows. A press, the wheel, leaving the view, or the handles hidden or gone end it |
| Pressed | the same tint, stronger (about 14 %) |
| Disabled | the palette's disabled text color (further from `Text` than `TextSecondary`) and the icon's disabled form; no fill |
| Checked / chosen | the accent: a filled rectangle (the shown tab: the toolbar panel's, and the active design's in the top bar, mitcad#2426), an outline (a toggle) |
| Taking picks | a command panel's selection button whose input the next click in the view goes to: checked (the accent fill, with its text in `AccentText`) and, in words, *Selecting…* (empty) or *Selecting… (2 selected)* (its own text in brackets; *Selecting… (2)* or *Selecting…* where the button's room is shorter: the state never moves a row or grows the panel); only one button at a time, the others their own text (*Select*, *None*, the count); its accessible description says it takes the picks. The button's room is never less than *Selecting…* alone needs, in both states: a row too narrow for it has its field under its label (mitcad#5732). The same look in the Floating card and the Docked panel, whose platform-styled button draws the accent fill itself while it is checked (mitcad#5732). Qt and AppKit alike (mitcad#3541) |
| Edited in the 3D View | a command panel's value whose value editor is open over the 3D View (a clicked arrow or ring, mitcad#3828, or the first key typed into a value field the panel gave the keyboard while its value has an arrow or a ring in the view, mitcad#4142): the field's label (with its parameter's name, *Distance (d4)*) in the accent and underlined, its weight and width as they are, so that no row moves; only one label at a time, plain again when the editor closes. The editor itself is a value field over the view (light, the selection's border, the error border while its text is no value), placed beside the handle's knob, out of the panels floating over the view and off the value boxes, inside the view, wide enough for an expression at the text size in use. Qt only: the AppKit frontend is not built (mitcad#3828) |
| Dragged in the 3D View | an arrow or a ring of a command panel's value whose field may take the keyboard, while it is dragged (mitcad#4638): the value as the drag gives it in a read-only box at the knob, where the value editor would open (above the knob, else below or beside it, out of the panels floating over the view and off the value boxes, inside the view), light with the selection's border, following the knob, no step buttons; a handle with a value box of its own shows only that box. The value editor open as its own handle's drag begins stays open instead, its text following the value, and has the keyboard again with the text selected after the release; one box at the handle, never two |
| Selected row | a band of the accent (`Action`, translucent) across the row's whole width, of the control radius, inset 2 px; also in a popup's list (the parameter suggestions), where a hovered row takes `HoverFill`, so that hover and selection differ |
| Highlighted row of a pop-up list | the selected row's band, the row's text in its usual colour: every drop-down's list (a combo box's, editable or not), a completer's, a list in a pop-up window (Command Search) and every menu's, context menu's and submenu's (mitcad#5565), in both themes and layouts; never the system's highlight colour as a square band (mitcad#2084) |
| Selected text | the palette's `Highlight` and `HighlightedText` (the accent with `AccentText`) in every field, also a field over the view (the sketch's value fields, in their light values, or their dark ones with *Dark value fields on a dark view* on a dark background, mitcad#5162); never `HoverFill` |
| Selected object | `Select` in the 3D view, the sketch, the drawings, the pickers and the Timeline |
| Focus | an accent ring on fields; none on flat buttons (they take no focus) |
| Error, warning | the level's border, fill, icon and word ([Messages and severity](#3-messages-and-severity)), never the color alone |
| Suppressed, rolled back | the object at one opacity (`kStateDimOpacity`, 0.35), not another hue |
| Context geometry | geometry shown around what is edited, not part of it: an inactive component while another is active (mitcad#420, when *Ghost inactive components* is on), the assembly around a design edited in place (mitcad#2353, always). In the 3D view it is drawn as a ghost: bodies see-through in their own color, lines, points and planes pale (`OcctViewer::ActiveScope`), still pickable and measurable; what is edited is drawn as usual. It has no Timeline row; the Browser shows it as read-only where it shows it at all |
| Set aside | geometry kept in sight for orientation but not to be used now, where picking it would be a mistake: the root's origin while another component is active whose occurrence moves or turns it (mitcad#3322), whose planes the model would read as the active component's own. In the 3D view drawn pale as context geometry, always (not only with *Ghost inactive components*), but not pickable; the one to use instead (the active component's origin) drawn as usual where it is. In the Browser its rows gray (`TextHidden`) and not selectable, their tooltip saying how to use them (activate the root); a folder's light bulb still works |

The selected row's band is painted by one function,
`paintRowBand` (`app/framework/WindowStyle.hpp`): the panels' trees call
it from their delegates, and the application's style (`IconSizeStyle`,
which wraps the platform's style at every Icon size) calls it for a
pop-up list's highlighted row, so no drop-down or completer needs a
delegate of its own. The unit test `popup_list_rows` (app.unit) paints
such rows with the palette's highlight set to pure red and fails on any
red pixel, an edge the band reaches or a square corner. A menu's
highlighted row is the same band through the same style (mitcad#5565),
checked by the unit test `accent_highlight` with an orange highlight. The
palettes the platform gives (the application's, and the ones Qt's GTK
theme gives menus, text fields and item views) take the accent as their
Highlight, HighlightedText and Accent through the same style
(`setAccentHighlight`), so that selected text, a focus ring and a slider's
filled part are never the system's highlight colour; macOS keeps the
system's accent (Colors rule 10). A table drawn
by a tree view (Edit Parameters' rows, a group's and a parameter's; the
Property Sets window's rows, a level's, a set's and a property's,
`browser/PropertyTable.hpp`, mitcad#5606, checked by the unit test
`property_table_band`) calls
`paintTableRowBand` from its `drawRow`, which also turns the style's
highlight off for every column's delegate (mitcad#2727), and every
column of it (its default delegate too) paints its cells through
`TableCellDelegate`, without the selected state, so that a style that
fills a selected cell and colours its text in colours of its own, not
the palette's, cannot hide a row's text under the band (mitcad#2955;
`control_contrast` in app.unit checks it on such a style), and without the
focus state, so that the current row, selected or not, has no square
frame or fill of the style's across it (mitcad#5611: Edit Parameters'
first group row framed in grey while nothing was selected). A table of
cells (a `QTableWidget`, which has no `drawRow`: the Annotations window's
rows, mitcad#5620) is a `BandTableWidget`
(`framework/BandTable.hpp`): it paints the selected rows' bands under its
cells before its own painting, across its columns so that the band
scrolls with them, draws its cells with the style's highlight
transparent, and paints every cell through `TableCellDelegate`, so that
a cell's icon (the Annotations window's Color swatch, Auto's two inks
and its frame) is drawn as on an unselected row, and without the focus
state, so that its current cell has no square frame of the style's
either: the current row shows as its band once selected, which the arrow
keys do as they move (mitcad#5691); the unit test
`annotation_table_band` checks it with a pure red highlight, on a
style with its own selection colors and, focused, on a style that frames
the current cell in red; a grid's
selected tile (the component picker, Insert from Library) is the same band
behind the whole tile, with its name in the text colour
(`library/PartGridLook`), and so is the selected row of the Groups list
beside it (`GroupListTree`, the same table band and cell delegate; the
unit test `part_grid_look` paints it with a pure red highlight and a
red focus frame and fails on any red pixel or a square corner). A plain
list in a card or popup (the parameter suggestions; Measure's History,
mitcad#5668) has `stylePanelListRows`'s `PanelListRowDelegate`
(`app/framework/WindowStyle.hpp`): the selected row the band, a hovered
one a band of the same place and radius in `HoverFill`, the style's own
selection colours transparent, the style's row height; the unit test
`measure_history_band` checks the band's rounded, inset corners in both
themes with a pure red highlight.

A drop-down option's picture that stands for text (a font's "Ag" sample
in Edit Text, mitcad#2758) is a mask drawn in the colour of the text
beside it (`maskIcon`, `InputDef::choiceImageMask`; a template image on
macOS), so it reads as the label does in both themes, on a highlighted
row and after a theme change; never a fixed grey. A picture with colours
of its own (a material's swatch) keeps them. Such a picture is a line
high (24 px) where the option's name must stay readable beside it.

A drop-down that opens a searchable picker (`PickerComboBox`: every panel
choice with `withChoicePicker`, such as Send to Slicer's Printer and
Process, and the Make card's Printer, Process and Material) changes its choice only in the open picker: the
wheel over the closed field scrolls the panel or card under it, the keys
that would step a closed drop-down (the arrows, Page Up, Page Down,
Home, End, typed text) do nothing, Space, F4 and Alt+Down open the
picker. Its options may be actions (New process…, Edit processes…), and
the pointer passing over a field must never run one (mitcad#2924).

The wheel never changes a closed drop-down of a panel's choice row
either (mitcad#3593): it scrolls the panel or card under the field, and
the choice changes only by a click in the open list, the keys of the open
list or a choice button. A wheel turned to zoom the view while the
pointer passed over a floating card stepped Extrude's **Extent** from
**Distance** to **To Object**, which took the distance's arrow away. The
open list still scrolls with the wheel.

The same rule applies to closed drop-downs in dialogs and other cards.
The wheel over a spin box or slider there steps its value only while the
control already has the keyboard. Click it or reach it with Tab before
turning the wheel. Otherwise the wheel scrolls the page or card without
changing the value or taking focus.

## 18. Alignment

- Every row's items stand on one center line: icons, text, fields and
  buttons of a row share its vertical center (`Qt::AlignVCenter`).
- A row whose text wraps to several lines beside a control (a command
  panel's check box with `InputDef::withWrappedTextBeside`) centers the
  control on the text's first line, not on the whole wrapped block and
  not at its top (mitcad#5437).
- A list beside buttons that act on it (a command panel's list of picks
  and its ✕, and ▲▼ for an ordered input) has its top level with the
  first button's top; the list never stands in the middle of a taller
  row, and the row takes no spare height of the panel (mitcad#5437).
- A panel's section of rows (Measure's checks and History under its
  result) is as high as its rows in every state: a list in it that sets
  its own height has a fixed vertical size policy, so unfolding it never
  spreads the panel's spare height between the section's rows
  (mitcad#5666).
- Cards line up on the view margins and with each other: a column's
  cards share their left (or right) edge, the bottom bar's ends line up
  with the side cards above it.
- A panel or bar does not change height with its content's mode.
- **Numbers on a decimal axis** (mitcad#4540). Numbers stacked in a
  column, or in the rows of one card or table, align on their decimal
  axis: the integer part ends at the axis (an integer's axis is its end,
  so `5` and `770` share their ones digit), a sign stands left of the
  digits without pushing them, the separator and the fraction follow,
  and the unit starts in a column of its own after the longest fraction;
  `°` and `%` stay against their number. Digits are tabular (one width,
  the font's `tnum`). One column holds one unit; a column whose unit
  changes row by row is not given an axis that would mislead. Text that
  is not one number with a unit (a point `(x, y, z)`, a word, a share in
  parentheses) starts at the block's left edge. A value in a larger type
  (a card's main value) stands on the same axis, measured in its own type.
  A long name wraps in its column before the block gives way; where the
  card is too narrow for the aligned block even so, the whole card falls
  back to values under their names, never row by row. The decimal
  separator is `.`. A lone number in a field or a sentence is not
  affected. Code: `framework/AlignedValues` (Measure's result card and
  callouts), `browser/DecimalAlignDelegate` (any item view: Parameters,
  Design Tables' numeric columns, right-aligned there); a column with one
  unit and fixed decimals (Properties' Mass, Purge Volumes) needs only
  tabular digits.

## 19. What not to do

- Two texts for one control by default (a label beside a button that
  says the same); the toolbar's labels under icons are this layout's one
  exception.
- Filler sentences: a list, menu or card that explains itself (a footer
  under the workspaces' list, a line under a list saying that a click
  chooses a row, a hint that retells the toolbar's buttons). A short hint
  stays only where an action cannot be seen (a double-click, a pick in
  the view a running command waits for).
- Accent lines, stripes or bars as decoration (the workspace block had
  one; removed in mitcad#1990).
- Stray bars or frames: a box around something that is already in a
  card, a framed group box inside a card.
- An Apply button on a command panel: Shift-click on OK starts the next
  one (chapter 16; Constraint had one, mitcad#3027).
- The default layout packed tighter at the cost of the design: such a
  wish goes behind Compact view (chapter 7; the toolbar panel cut around
  the orientation cube on every window was one, mitcad#2872).
- OK and Cancel that swap places, have a button between them, stand
  elsewhere than at the panel's bottom right, or are two rows of a form
  (the drawing title block's Done and Cancel were, mitcad#3027).
- Duplicated controls: the same command in the top bar and in a card's
  header, a second search field, a toolbar button and a card's button for
  one action.
- A radius, a color, a space or a font size of a widget's own.
- A status color as decoration, or a level told by its color alone.
- A handle in the view that takes no drag: drawn faint, grey or dark as
  if disabled, or an arrow without a caption that looks like one
  (chapter 16, Handles in the view; GitHub mitcad/Mitcad#1195).
- Words in capitals for styling, or ids and coordinates in a label.
- A setting as a row of its own where a context menu or the toolbar
  says it in place.
- A panel whose rows ask the window to be taller than its screen: a
  panel beside a workspace's view (the drawing's) scrolls its rows up and
  down under its title where the screen has no room for them all, and
  the same warning there comes once,
  with how many times it applies, not as a row each (GitHub
  mitcad/Mitcad#694: 141 rows of "a body is gone" made the window taller
  than the screen, and it stopped answering).
- A row of text chips, a drop-down list or loose text in the toolbar
  panel (chapter 13).
- Tabs cut to fit a narrow card ("Libr…"): a drop-down choice instead
  (chapter 14, Tabs in a narrow card).
