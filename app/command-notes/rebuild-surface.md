<!-- SPDX-License-Identifier: MIT -->
# Rebuild Surface (mitcad#6976)

`surface.rebuild` (Surface, Modify, after Fair Surface; the model's
[`rebuild_surface`](../../core/model-api/src/reference/sweeps-surfaces.md#rebuild_surface)),
in `app/commands/RebuildSurfaceCommand.cpp`. No default shortcut; found by
rebuild, refit and simplify too.

- **Faces/Body** (`faces`): faces of one surface body, or the body for all
  of its faces. **Tolerance** (`tolerance`): 0.02 mm to start with.
- **Mode** (`mode`): Automatic, or Degree and Spans, which shows **Degree**
  (2 to 7), **Spans U** and **Spans V** (1 to 200). Whole numbers; others
  are refused in the panel.
- **Edge Continuity** (`continuity`): the choices of the other surface
  commands, G1 (tangent) to start with.
- **The readout before OK** is the panel's note, from the preview's
  `rebuilt_faces`: `Control points: 81 × 6 before, 21 × 6 after` and
  `Deviation 0.0004 mm of tolerance 0.02 mm`. Several faces: the sums of
  their control points and the largest deviation. Faces that stayed are
  counted with the reason: no face has fewer control points, fewer do not
  fit within the tolerance, or they are not B-spline faces.
- **Refused in words** by the model, the face painted: a trimmed face, no
  fewer control points within the tolerance, a chosen net that leaves the
  tolerance or the edges.
- **How the note gets there**: `previewReported` keeps the report's faces in
  the state object `rebuilt` and asks for the preview again when they
  changed (it is computed already); `note` reads them. Reopening the feature
  previews it, so the note is there too.
- **Logged**: `Added rebuild surface of <n> faces` or `Added rebuild surface
  of a body`; the readout as `Panel Rebuild Surface note: …`.
- **Tests**: ui-rebuild-surface (Linux), app.ui-windows-rebuild-surface,
  app.ui-macos-rebuild-surface, one shared script
  (`tools/ui-scripts/rebuild-surface.mitcad-ui`); the menu's entry in
  ui-solid-menus.
