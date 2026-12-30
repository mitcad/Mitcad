# MitCad document API reference

The model API reference, one file per topic. `model_reference` (MCP) and the
generated API reference (`tools/api-reference`) read the files in this order
(`core/mcp/src/lib.rs`, `REFERENCE_FILES`).

A new section goes at the end of its topic's file; no list names its headings.

An agent sees the headings in two steps. `model_reference` without arguments
gives the contents: each topic's title (a file's `#` heading) with the `##`
headings of its sections. `model_reference {"topic": "Sheet metal"}` gives one
topic's `##` and `###` headings. Both come in pages when they grow long, so a
heading needs no shortening for room: write it for its reader, and give a
section that agents should see in the contents a `##` heading.

| Topic file | Holds |
|---|---|
| [core.md](core.md) | MitCad document API: the overview, values, units and expressions, identities and topological names, references to geometry, errors, the classes of commands and queries, the timeline, scripts, the design policy, adding to the API, progress and caches |
| [documents.md](documents.md) | Documents, files and version history: design files, saving, version history, projects, remote repositories, edit locks, live updates and undo |
| [parameters.md](parameters.md) | Parameters, configurations and properties: parameters and their groups, configurable designs, forms, published parameters and design properties |
| [sketch-geometry.md](sketch-geometry.md) | Sketch geometry: sketches and their commands, curves, texts, blocks and edits of sketch geometry |
| [sketch-projections.md](sketch-projections.md) | Sketch projections and profiles: projections of model geometry into sketches, profiles and references of sketches to other components |
| [sketch-constraints.md](sketch-constraints.md) | Sketch constraints and dimensions: constraints, dimensions and degrees of freedom of sketches |
| [sketch-3d.md](sketch-3d.md) | 3D sketches and curves: 3D sketches, curves on faces, projected curves and curve features |
| [construction-measure.md](construction-measure.md) | Construction geometry, measuring and analyses: construction planes, axes and points, measuring, Check Geometry and analyses |
| [solid-features.md](solid-features.md) | Solid features: extrude, revolve, primitives, booleans, split, bodies, move and copy, mirror and patterns |
| [sweeps-surfaces.md](sweeps-surfaces.md) | Sweeps, lofts and surfaces: sweep, loft, pipe, helix and coil, emboss, wrap, surface fills and networks, form bodies and knurls |
| [dress-ups.md](dress-ups.md) | Fillets and chamfers: fillet, chamfer and the roundings of edges |
| [face-features.md](face-features.md) | Shell, draft and face features: shell, draft, offset face, move face, press pull, and replacing, deleting and splitting faces and bodies |
| [holes-machine-elements.md](holes-machine-elements.md) | Holes, threads and machine elements: holes, threads, clearance holes by screw size, fasteners, gears, bearings and plastic part features |
| [sheet-metal.md](sheet-metal.md) | Sheet metal: sheet-metal bodies and features, bends, reliefs and the flat pattern |
| [assemblies.md](assemblies.md) | Assemblies: components, occurrences, joints, motion, flexible parts, positions, exploded views and interference |
| [linked-designs.md](linked-designs.md) | Linked designs and libraries: linked designs, component libraries, Replace Component, Mount Component, purchased items and flow data |
| [drawing-views.md](drawing-views.md) | Drawing views: drawings, their sheets and views, sections, hidden lines, shaded views and flat pattern views |
| [drawing-annotations.md](drawing-annotations.md) | Drawing annotations: drawing dimensions, hole callouts, tables, leaders, title blocks and the look of annotations |
| [import-export.md](import-export.md) | Import and export: file formats, imports, meshes, point clouds and exports |
| [manufacturing.md](manufacturing.md) | Manufacturing: CAM, router milling, nesting, cut sheets, kerf cuts and circuit boards |
| [printing.md](printing.md) | 3D printing: print profiles, print plates, filaments, support and print regions and print checks |
| [build.md](build.md) | BUILD: profile assemblies, timber construction and casework |
| [app-and-agents.md](app-and-agents.md) | The application and agents: tutorials, comments, appearances, materials, render and camera, display, design review, Optimize Design and feedback |
| [simulation.md](simulation.md) | Simulation: simulation studies: structural, thermal, modal, buckling, nonlinear and topology studies, their meshes, conditions, contacts, bolts, beams and shells, solving and results |
| [drafting.md](drafting.md) | Drafting in drawings: 2D drafting in a drawing's model space and its sheets' paper spaces: entities, the command line, snaps, layers, texts, dimensions, hatches, blocks, plotting, DXF and DWG files, external references, images, constraints and viewports |
