# Design hierarchy and terminology

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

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

A design's **preset** names how its root starts and what its design
policy allows: **Hybrid**, **Assembly**, **Component** and **Drawing
Only** (mitcad#5815: drawings, 2D drafting and purchased items, no model
geometry; a schematic kept with the assembly that links it). User-facing
text says *Drawing Only design* or *the Drawing Only preset*, never
*drawing part* or *drawing component*; its component in an assembly is a
linked component like any other. The Browser's policy badge tells the
presets apart by shape, not hue: Component solid, Assembly outlined,
Hybrid a faint fill, Drawing Only outlined on a faint fill, Custom a
dashed outline.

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
