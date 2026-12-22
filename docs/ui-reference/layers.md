# Layers and drawing panel

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

> Proposed or unsettled choices here are local observations pending review.

**Layers** (the owner's decisions of 14.12.2026). One convention for a
sketch's layers and a drawing's 2D drafting layers (mitcad#4743: its
model space and its sheets' paper space), with the states' established
drafting meanings, since the people who draft know them:

- **Locked**: visible but drawn faded, snapped to, not edited. Both.
- **Visibility**: the eye, **On** and **Off** (off: not drawn), in both.
  **Freeze** (not drawn and not regenerated; the current layer cannot be
  frozen, a frozen layer cannot be made current) and, in a model space
  viewport, **VP Freeze** (frozen in that viewport only) are drafting's
  alone.
- **Color**: while a sketch is edited, its solve-state colors win over
  its layers' colors; a sketch not edited, and drafting always, draws an
  entity in its layer's color unless the entity has a color of its own.
- **Isolate Layer** turns the other layers off and locks them,
  **Unisolate** gives them back their states: both. **Layer Previous**
  (the states before the last layer change) is drafting's alone.

The rest is drafting's until sketches have the same parts:

- **Plot**: the layer is printed or not.
- **The layer list** (`DraftLayerList`, reusable: it knows no drawing)
  has two forms (mitcad#5543). **The drawing panel's** is compact and,
  as every panel list, never scrolls sideways
  ([Lists and trees](lists.md#6-lists-and-trees) rule 5): one line per layer
  without a header, from the left the current layer's mark
  (`layer-current`, its name in bold too; a click on the mark of another
  layer makes it current), **On** (the eye open or crossed out),
  **Freeze** (a snowflake or a sun), **Lock** (a closed or an open
  padlock), in a viewport's panel **VP Freeze** (a snowflake), each an
  icon a click turns and whose tooltip says the state and what a click
  does, then the layer's color swatch and its name, elided at its end
  with "…" to the room left, the whole name (and its description) in its
  tooltip. Its other columns are not in the panel: **Layer Properties…**
  (the layer tools' first row) opens the full list in a dialog of its
  own, which reads, from the left: Name, Current, On, Freeze, Lock,
  Color, Line Type, Line Weight, Transparency (mitcad#5224: in percent,
  read only), Plot, Plot Style only in a drawing of named plot styles
  (mitcad#5225; *Normal* for a layer without one), and VP Freeze only
  for a viewport, right after Name (mitcad#5347); there a state is a
  check box that a click anywhere in its cell turns (Qt's own toggle is
  off, so that a click on the box turns it once), and the dialog may
  scroll sideways. In both forms the click asks the model, and the answer
  fills the list again; the selected row is the inset accent band of a
  table's rows ([Lists and trees](lists.md#6-lists-and-trees)), never a filled
  row that hides its states. A name is edited in place (double-click or
  F2), layer 0's never. Selecting a row in the panel shows that layer's
  Color, Line Type, Line Weight, Transparency, **Plot** (a check box),
  Plot Style (in a named drawing) and Description below the list in
  place, without rebuilding the panel, so that the click that selects a
  row also turns the state it was on.
- **The current layer** is a choice at the top of the Layers section
  (*Current Layer*, mitcad#5543): each layer's On, Freeze and Lock icons
  and swatch before its name, a frozen layer offered but off (it cannot
  be made current); choosing one makes it current. It stays beside its
  label while the current layer's icons and whole name fit there, and
  otherwise goes under it across the panel ("A narrow form",
  below): its closed form never shows the icons without the name. On the
  ribbon it is the icon button with ˅ (see the ribbon below).
- **Colors** are drafting ink as an annotation's Color is (see
  [Colors](colors.md#4-colors)): named in words beside their swatch (*Red*,
  *Color 30*, a true color as its `#rrggbb`), the index colors 1 to 8
  in the choice, *Index Color…* and *True Color…* asking in a dialog.
  *ByLayer* and *ByBlock* are offered for an entity's color, line type
  and line weight, never for a layer's.
- **The Properties section** of the selected drafting entities shows a
  property they share chosen and one where they differ with nothing
  chosen (no *Varies* text of its own), as the selected annotations'
  Color does. On a locked layer its fields are off and a warning says
  why in words.
- **The Model tab's selection** (mitcad#5217) shows the same section in
  the drawing panel, titled with its count (*1 Entity Selected*, *7
  Entities Selected*), built again after each click, window, Quick
  Select or Esc; while a command asks for input the panel stays as it
  is (it follows the selection again once the command ends). The common
  rows are followed by **Transparency** (an editable choice: ByLayer,
  ByBlock, or a percent typed) and, in a drawing of named plot styles
  only, **Plot Style**. A selection of one kind adds that kind's rows
  after them, labelled in Title Case as the model names them (an
  attribute by its tag, a dynamic property by the block's label): a row
  with a list is a choice, another a field typed and set by Enter or by
  leaving it, a value worked out or read only plain text. A layer's
  Transparency is a field below its Line Weight in the Layers section.
- Labels are Title Case input labels (*Line Type*, *Line Weight*, *Line
  Type Scale*, *Show Line Weights*, *VP Freeze*); "line type" and "line
  weight" are two words in every text a person reads. An angle's label
  carries its unit, *Rotation (°)*, as a length's does.
- **The drawing panel's sections** (mitcad#5347). Layers, Named views
  and Properties are headings that fold, as Drawing settings is: the
  heading with its arrow, its rows hidden and shown again by a click,
  and the panel remembers each one's state while the drawing is open.
  The panel keeps its width, so its rows follow
  the narrow form of [A parameter form](forms.md#a-parameter-form): a label that would take more than
  45 % of the form or leave its control too narrow for its value goes
  above the control, 2 px over it, and wraps; a value is never elided.
  No label beside its field is wider than 45 % of the form, in any of
  the drawing panel's panels: a longer one there wraps within it, so
  that one long label does not narrow every value column.
  A switch is a check box that carries its own label (*Plot Line
  Weights*), never a label beside an unlabelled box; it has a row of its
  own, and a click on its text toggles it. This holds in every panel of
  the drawing panel (mitcad#5885): a view's, a table's, an annotation's,
  the drawing's settings, a model space view's *Show Frame*, and a tool's
  options, whose switches take the option's label as their text. The layer tools
  are icon buttons in one line that wraps only where the panel is too
  narrow for them all (mitcad#5543; *Tool buttons in a panel* in
  [Cards](cards.md#14-cards)): New Layer, Layer Properties…, Make Current,
  Delete Layer, Merge Layers…, Isolate Layer, Unisolate, Thaw All,
  Turn All On, Unlock All and Layer Previous, each named with what it
  does in its tooltip; a command the ribbon offers too keeps the
  ribbon's icon. A field that waits for a pick (Match Properties
  From) shows a placeholder saying what to pick, and the entity it
  names is named by its place in the selection (*Selected Entity 2*),
  never by its handle. **The Model tab with nothing selected** shows
  *Model* as its title and the model space's own sections, **New
  Entities**, Layers and Named views, not a sheet's size, plot settings
  or Drawing settings; going back to a sheet's tab builds the sheet's
  panel again. New Entities (mitcad#5543) shows what an entity drawn
  next takes, each row editable and set at once as one undo step (the
  drawing's current variables): Layer, Color, Line Type, Line Type
  Scale, Line Weight, Transparency, Text Style, Text Height, Dimension
  Style and, in a drawing of named plot styles, Plot Style; Quick Select
  and Select Objects stand above them, side by side at the left of their
  row.
  **The Properties section's header** of the Model tab's selection
  (mitcad#5543) is a type filter (*All (5)*, then each type with its
  count, *Line (3)*; choosing a type narrows the selection to its
  entities), then Quick Select and Select Objects as icon buttons (the
  command line's Quick Select, and Select, which picks a new selection).
- **The panel's width** is 280 px until its edge is dragged, at least
  230 (mitcad#5543): at both no list shows a sideways scroll bar.
- **The command line's strip** keeps its height once a command has
  asked something: from then on its prompt's and its message's lines
  keep their room while they are empty, so the drawing area does not
  move as commands ask and answer (before the first, the strip is the
  field alone, leaving the panel and the sheet their room). It and the snap
  toggles under it line up with the bar above at both ends, clear of
  the window's edges (in the Floating layout the view margin, 12 px,
  also under the toggles, where the window ends; in the Docked one the
  status bar is under them). The version watermark keeps to the lower
  right of the drawing area shown, the sheet or the Model tab's, never
  over the command line. **The pointer's coordinates** stand at the drawing
  area's lower left on a line of their own, and the UCS icon's corner
  stands above that line, never over it.
- **The layer tools** (mitcad#5224) keep the established names: New
  Layer, Make Current, **Delete Layer** and **Merge Layers…**, Isolate
  Layer, Unisolate with **Thaw All**, **Turn All On** and **Unlock All**
  beside it, Layer Previous; a tool that would change nothing is off.
  The command line has them under their classic command words (`layer`
  and `LA`, `laythw`, `layon`, `layoff`, `layfrz`, `laylck`, `layulk`,
  `laydel`, `laymrg`, `laycur`). Delete Layer of a layer with entities
  asks first (proposed for the owner to confirm, mitcad#5224): a
  Question dialog, since Undo takes it back, saying the layer and how
  many entities it has, a *Move To* choice of the other layers (layer 0
  chosen), and the buttons **Move and Delete** (the default), **Erase
  and Delete** and Cancel. Merge Layers… is a dialog of the layers as
  check boxes (the selected one ticked) and an *Into* choice, its
  buttons **Merge** and Cancel. Where the layer states go in the panel
  (or a dialog) is not settled: until it is, they are the Layer
  command's *State* option.
