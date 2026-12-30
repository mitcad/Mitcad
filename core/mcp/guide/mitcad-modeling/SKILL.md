---
name: mitcad-modeling
description: How to model well in MitCad through its MCP tools, so that a design stays editable - design intent and named parameters, placement on references, fully constrained sketches. Read it before building or changing a design in MitCad, then the topic that fits the task.
---

# Modeling in MitCad

<!-- SPDX-License-Identifier: MIT -->

These guides say how to model well in MitCad. What exists (the commands,
queries and feature types, and their fields) is in the reference:
`model_reference` with topic, section, query, command, feature or search.

Read the topic whose line below fits the task, one at a time. A topic is
`model_reference {"guide": "<id>"}`, the resource `mitcad://guide/<id>`,
or, as a skill, the file `references/<id>.md`.

## Topics

- [principles](references/principles.md): before any modeling task; intent, parameters, feature order, names and groups.
- [choosing-features](references/choosing-features.md): when several features could make the shape; choose the one that preserves its purpose; where fillets, lofts and booleans fail.
- [sketches](references/sketches.md): before the first sketch or a sketch edit; joined geometry, constraints, dimensions and projections.
- [references](references/references.md): before placing a sketch, component or feature; stable parents and geometry that follows edits.
- [changing-parts](references/changing-parts.md): when a placed profile, fastener or component is to be another one, another size or from another library; which command keeps its joints, lengths and cuts, and what to check afterwards.
- [verification](references/verification.md): after every modeling change; status, dimensions, bodies, pictures and recovery.
- [3d-printing](references/3d-printing.md): when a component is to be FDM/FFF printed; orientation, fits, printable details, manufacturing checks and the export for a slicer.
- [bug-reporting](references/bug-reporting.md): when a result is unexpected (a refusal or failure you cannot explain, wrong geometry, misleading text); the evidence to collect, how to collect it safely, and a report template.
- [feature-request](references/feature-request.md): when the user pressed Refine with AI in Send Feedback, or asks for help writing a wish for MitCad; what, why and how, a short interview, the features that exist, and the fill of the form.
- [configurable-designs](references/configurable-designs.md): when a design is to be configured by its user (options on a form, a family of sizes) or a configurable design is inserted; typed and published parameters, sections, rows, repeating by values.
- [drafting-2d](references/drafting-2d.md): when a drawing's 2D drafting is drawn, changed or read (lines, arcs, texts, hatches, blocks in its model space or a sheet's paper space); the command line, entities written and read back in pages.
