<!-- SPDX-License-Identifier: MIT -->
# Detail View on a model space view (mitcad#6960)

`drawing.detail_view` takes a model space view, or a detail of one, as its
parent; the model's side is
[details of a model space view](../../core/model-api/src/reference/drafting.md#2d-drafting-details-of-a-model-space-view).
The clicks, the preview, the panel and the handles are a detail view's.

- **Which views show the drafting**: `showsModelSpace`
  (`app/drawings/ViewName.hpp`), true for a model space view and for a view
  the `drawing` query gives as `"model_space": true`.
- **Drawn** from `drafting_view`'s tiles as a model space view is
  (`DrawingWorkspace::paintSheetDrafting`), clipped to an ellipse in its
  window where the answer's `viewport` has a `circle`, and turned by its
  `rotation`, that of the view it is made from. Such a view is no
  viewport of its own (`modelSpaceViewport` gives none): no double-click
  into it, no frame handles, no Show Frame.
- **Its panel** leaves out what only a 3D model has: Hidden Edges, Tangent
  Edges, Shaded, Edges, Center Marks, Sketch Dimensions and Model
  Annotations.
- **Section, Projected and Auxiliary View** are turned down at the first
  press on such a view: `DrawingSheetView::setParentRefused` asks
  `DrawingWorkspace::parentRefused`, which shows a hint in the status line;
  the press picks and drags nothing and the tool stays. A view selected
  before Projected View starts, or right-clicked for its menu, is turned
  down the same way.

Logged for UI tests: `Drawing view <id> turned down for <command id>: a view
of the drafting`. Tests: `app.unit` (`app/tests/drawing_parent_refused.cpp`),
`ui-drafting-detail-6960` (Linux).
