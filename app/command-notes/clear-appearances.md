<!-- SPDX-License-Identifier: MIT -->
# Clear appearances in the shaded view (mitcad#8199, GitHub mitcad/Mitcad#2169)

A body or face whose appearance has a transmission (Glass, Polycarbonate) or
an opacity below 1 is drawn see-through in the shaded styles, whether the
appearance is its own, its material's or its component's, and in every placed
copy.

- **How see-through:** `Appearance::visibleOpacity`, opacity × (1 − 0.9 ×
  transmission), as the web page has it (`GlbWriter::material`): clear glass
  is 10 % opaque.
- **With the display state:** `OcctViewer::lookTransparency` is the more
  see-through of the state's (`stateTransparency`: Transparent, Fade Bodies,
  ghosts, inactive components, Translucent) and the appearance's. A body
  see-through by its state is drawn in one look, without its faces' own.
- **Faces:** each face's own transparency (`makeBodyObject`,
  `TexturedBody`). A closed body clear all over is drawn without its back
  faces, one layer; one with opaque faces too shows their insides.
- **Edges:** as an opaque body's. Shaded draws none; there a clear body
  shows its own, as a transparent one does.
- **Picks:** as an opaque body's (`PickInfo::clearLook`): a click takes its
  face, and what its faces hide is not picked through them, by a body's own
  object, also one shown again as set aside (`unparkBody`), and by an
  instanced copy (`showInstancedCopies`): `bodyPickInfo` tells it for all.
  Going through a body is Transparent's alone.
- **Drawn opaque** in the wireframe styles, with Component Colors (the
  palette's colors) and under the rendered view's image, where the bodies'
  depth hides the overlays behind them (`clearLooksDrawn`).
- **Drawn anew** when only the transparency changes: it is compared with the
  color and the texture (`sameViewLook`), is in the key of an instanced set
  (`instanceLook`) and in the check of what is drawn (`drawnLookFault`).

Tests: `tools/ui-clear-appearances-test.sh`.
