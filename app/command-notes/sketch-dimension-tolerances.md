# Tolerances of sketch dimensions and of a hole's diameter (mitcad#8219)

**Sketch dimensions.** The value editor of a placed dimension
(`SketchController::editDimension`) has a ± button, *Tolerance…*, beside
its field, as the R/Ø switch is (`addEditorTolerance`; Ctrl+T, Cmd+T on
macOS), and the dimension's context menu has *Tolerance…* after *Edit
Dimension*. Both open the annotations' tolerance dialog
(`askAnnotationTolerance`) with the dimension's kind, value and the
design's length unit (`SketchController::editDimensionTolerance`). A value
typed before it is taken first, as an undo step of its own; a value that is
refused stays in the field and no dialog opens. The label of a derived
offset has neither.

The sketch draws the tolerance after the value, limits in the value's
place, in the Name text mode after the name
(`SketchOverlay::dimensionText`, from the `sketch` query's
`tolerance_text`).

**Hole.** ± beside Diameter in the Hole panel opens the same dialog; a line
under the field shows the tolerance in the design's unit (`toleranceWords`)
when there is one. It is off, and OK leaves the tolerance out, for a tapped
hole, a press fit and a nut pocket in a bore that is there already
(`tolerancedDiameter`).

Tests: `tools/ui-sketch-inch-entry-test.sh` (± on an inch design),
`app/tests/tolerance_unit.cpp` (the words).
