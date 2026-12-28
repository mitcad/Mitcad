<!-- SPDX-License-Identifier: MIT -->
# fx: on sketch dimensions linked to a parameter (mitcad#7410)

A sketch dimension whose value is a parameter's name alone (`Width`, `d10`)
shows `fx:` before the value, as one with a formula does. The model tells
which these are: the `sketch` query's `parameter_link`
([the API reference](../../core/model-api/src/reference/sketch-constraints.md#dimensions-linked-to-a-parameter)),
never the name, since a dimension's own number has one too.

- `DimensionData::parameterLink` (`SketchModel::load`, and
  `addDerivedOffsetLabels` for an offset without dimensions), read by
  `SketchOverlay::dimensionText`. Its callers show the same text: sketch
  mode, the step list's rows (`SketchItemList::dimensionRow`), Show
  Dimensions (`ShownDimensions::layouts`) and Print Sketch
  (`MainWindow::printCurrent`).
- Two dimensions of one sketch on one parameter both have `fx:`; the
  design does not store which of them it was made for.
- Dimension text Name shows the name alone, and Name = value `Width = fx:
  20.0000`. A driven dimension keeps its parentheses without `fx:`. The
  tooltip and the value editor are as they were.
- **Logged**: `Dimension texts: k1 fx: 20.0000, …` as a sketch opens and as
  Dimension text changes; `Shown dimension texts: Sketch1 k1 fx: 20.0000, …`
  when the texts that Show Dimensions draws change.
- **Tests**: ui-sketch-parameter-links and its Docked pass
  (`tools/ui-scripts/sketch-parameter-links.mitcad-ui`: a user parameter, a
  picked and a typed name, Name = value, Undo and Redo, the step list, Show
  Dimensions).
