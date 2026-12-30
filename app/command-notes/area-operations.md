<!-- SPDX-License-Identifier: MIT -->
# New Bodies and New Components of Extrude and Revolve (mitcad#7513)

The Operation drop-down of Extrude (`solid.extrude`) and Revolve
(`solid.revolve`) lists New Body, New Bodies, Join, Cut, Intersect, New
Component and New Components. The two in the plural make a body, or a
component with its body, of each selected area
([the model's rules](../../core/model-api/src/reference/solid-features.md#new-bodies-and-new-components)).
Every other command keeps the five of `kOperations`.

- **The rows** are shared: `areaOperationInputs(oneArea)`
  (`commands/CommandSupport.cpp`, the choices `kAreaOperations`) in place of
  `operationInputs()`. `oneArea` says when the profile is a body face, which
  is one area: the two are then not listed, and `keepOfferedOperation`, called
  as Profiles change, sets a chosen one back to New Body or New Component.
- **What makes bodies**: `operationMakesBodies`
  (`commands/OperationFields.hpp`) is true for the four that make bodies.
  Objects, Local Bodies, Affected components and Keep Appearances hide by it,
  and `participants` is left out. New places that ask whether an operation
  makes bodies use it, not a comparison with `new_body`.
- **MitCad never chooses the two**: neither the automatic operation nor a flip
  sets or changes them. Repeat and Make Default keep them as any choice.
- **The preview** draws each body by itself in the look of a new body
  (`CommandSession::showPreview`).
- **Hybrid assembly**: New Components asks once before it makes them, as New
  Component does (`CommandSession::askBeforeComponent`).
- **The timeline and the Browser**: one cell and one History row.
  `FeatureInfo::madeComponents` (`browser/DocumentSnapshot.hpp`) has all the
  components of a feature, from the `timeline` query's `made_components`. The
  color mark is the made component's when there is one, else that of the
  component the feature is in.
- **Logs**: `Extrude: Operation = New Components`, `Added extrude (New
  Components), distance …`, `Added revolve (New Bodies), …`.

Tests: `ui-area-operations` (Floating; `ui-area-operations-docked` Docked),
`app.ui-windows-area-operations` and `app.ui-macos-area-operations`, all on the
input script `tools/ui-scripts/area-operations.mitcad-ui`, and the pictures of
`ui-area-operations-looks`.
