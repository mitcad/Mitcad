# Silhouette Curve (mitcad#7003)

**Silhouette Curve** (`surface.silhouette_curve`, `silhouetteCurveCommand` in
`commands/SilhouetteCurveCommand.cpp`, icon `silhouette-curve`) makes the
model's [`silhouette_curve`](../../core/model-api/src/reference/sketch-3d.md#silhouette_curve):
the curves where faces turn away from a direction, or where their draft along
it is an angle.

- **Places:** its home is the Surface tab's Curves group after Intersection
  Curve (in the menu, no button); a repeat ends Solid › Create › Curves. Its
  label under an icon is *Silhouette*. No shortcut.
- **Inputs:** *Faces/Bodies* (faces and bodies, no mesh bodies), *Direction*
  (what Draft's Pull Direction takes: `isPlanar` or `isAxial`), *Draft Angle*
  (default 0 deg) and *Flip*.
- **`build`** writes the picked faces into `faces` and the bodies into
  `bodies`, `flip` when on, and `angle` only when it is not 0, so that a
  silhouette makes no parameter. Editing loads all four back; a direction
  fixed in space, which has no pick, is not opened (`canEdit`).
- **The preview** draws the curves (`Preview curve: N point(s) in 2 curves
  from …`), as every curve feature's.
- **Log:** `Added silhouette curve on %1 face(s) or bod(ies)`, then `, draft
  angle %1 deg` when it is not 0 and `, flipped`.
- **In the Browser** it is under Construction with its light bulb
  (`DocumentSnapshot::Feature::makesCurve`).
- **Tests:** ui-silhouette-curve (Linux), `app.ui-windows-silhouette-curve`
  and `app.ui-macos-silhouette-curve`, all with
  `tools/ui-scripts/silhouette-curve.mitcad-ui`: a lying cylinder's side and
  the Z axis picked, 3 degrees, Flip, OK; reopened and set back to 0. Its
  icon and folder: `document_snapshot`.
