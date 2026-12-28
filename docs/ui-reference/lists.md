# Indentation, columns and labels

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 6. Lists and trees

Every list and tree of the app has one compact indentation (mitcad#1214;
before it, most kept the style's 20 to 30 pixels a level and put their
items far from their headings). It is defined once, in
`app/framework/PanelTree.hpp`, by what the view shows:

| Kind | Indentation | What it is | Examples |
|---|---|---|---|
| **Tree** (`panel::Indent::Tree`) | 16 px a level (`kTreeIndentation`) | Nested levels that fold | Browser, Projects panel, the component and folder pickers, the Parameters and Property Sets tables, Keyboard Shortcuts |
| **Grouped list** (`panel::Indent::GroupedList`) | 12 px (`kGroupedListIndentation`) | One level of items under their groups' headings | Materials window, Printers and Processes managers, the rule palette, a print value's choices, the Keyboard and Mouse Overview |
| **Flat list** (`panel::Indent::Flat`) | 0 | Rows without children | Version History, Command Search, the command panel's lists |

The indentation also sets the gap between a fold arrow and its item's
icon or text: every style draws the arrow centred in the indentation's
step, and the item begins at the step's end. The Projects panel's tidy
gap is nothing but its 16 px step (mitcad#393; no delegate, style sheet
or spacing of its own), so every tree has that gap, and a grouped list
whose headings fold a slightly smaller one; the styles' 20 to 30 pixels
were what left the arrows far from the names. A flat list has no arrows.

1. **Where it is made.** Every `QTreeView` and `QTreeWidget` calls
   `panel::setCompactIndentation(view, kind)` where it is made (a
   subclass may call it in its constructor), and never
   `setIndentation` with a number of its own.
2. **Only the indentation.** The helper changes the indentation and
   nothing else: a view's root decoration, folding, item flags and
   headings stay as the view sets them. A grouped list whose headings
   fold (the Printers and Processes managers, the Keyboard and Mouse
   Overview) keeps their arrows in its 12 px step: Qt's styles draw the
   branch arrow in a 9 px decoration centred in the indentation, so 12
   leaves it whole with a margin on each side. A grouped list without
   arrows (the rule palette, a print value's choices) hides the root's
   branch space itself, so that its headings start at the left edge and
   the items one 12 px step in. The Materials window does so for its
   places' headings, which never fold, while its class headings, a step
   in, fold by their arrows (mitcad#3179). An arrow that is drawn always
   folds: a list never shows one it does not let the user use. What the
   user folded stays folded when the list is rebuilt, also when a row
   moves to another place in the tree: a component moved to another
   parent keeps its row's state and its rows' states at the new place,
   and gets them back with Undo (mitcad#3632). A pasted copy of a
   component opens and folds as the copied component's rows do, matched
   row by row, and rows the source has not open as usual (mitcad#3665).
   A search opens the groups with a match for the time it lasts and
   leaves the user's folding as it was.
3. **The macOS frontend** follows the same values: an AppKit outline
   view takes its `indentationPerLevel` from the shared view's
   `indentation()` or from `PanelTree.hpp` (the Browser's
   `kTreeIndentation`), never a number of its own.
4. **The name keeps its width** (mitcad#4112). In a list with a name
   column and secondary columns (a place, a path, a description), the
   name column is as wide as the widest name of all the listed rows, also
   those scrolled out of sight; a short column that must stay whole (a
   shortcut) keeps its width too, and the secondary text takes what is
   left and is elided at its end with "…", the whole text in its tooltip.
   A name is cut only when it alone is wider than the room left beside
   the columns that stay whole. Secondary columns are never sized to their
   contents: one long line among the rows would leave every name a few
   letters. Command Search and Recent Commands follow this
   (`commandSearchColumns` in `app/framework/CommandSearchPlace.hpp`).
5. **A panel list never scrolls sideways** (mitcad#5543). A list or tree
   in a panel or a card (the drawing panel's layer list, Named views,
   Shows, Column Order) is as wide as its panel: its horizontal scroll
   bar is off (`Qt::ScrollBarAlwaysOff`), its last or name column
   stretches over the room the others leave, and a text longer than its
   room is elided at its end with "…", the whole text in its tooltip;
   rule 4 then applies within that width. Columns that do not fit the
   panel's least width go to a dialog (the drawing panel's Layer
   Properties…) or to the selected row's fields below the list, never to
   a sideways scroll. Only a dialog or a window the user resizes may
   scroll a wide table sideways.
6. **A column keeps its header's room** (mitcad#5572). No column of a
   table is narrower than its header's label needs whole (with the sort
   indicator's room in the sorted column); short columns of numbers, check
   boxes or limits are as wide as their header and values need, not a
   fixed guess, and the text column (a comment, a description) takes the
   table's free width, never less than its own header. A header or cell
   cut all the same (a column the user narrows) ends in "…", never in a
   clipped letter (the header view's text elide mode is set explicitly),
   and a cut text is whole in its tooltip. Edit
   Parameters follows this (`fitParameterColumns` in
   `app/browser/ParameterColumns.hpp`).
   No column is wider than its longest text needs (mitcad#5632): a name,
   formula or value column is as wide as its longest text (numbers on
   their decimal axis), never a fixed guess that cuts every formula while
   the short columns stand half empty; only the text column takes the free
   width. A name or value column may have a most of its own, a formula
   column has none: a most cuts every long formula while the text column
   stands half empty. Short of room the columns give in by rank: first the
   short columns (a slider, limits) narrow towards their least, then the
   formula and the text column share what is left beside the whole name,
   each up to its longest text and an equal share otherwise, the share one
   does not need going to the other; if the name is still not whole, the
   secondary columns are hidden, the slider first and then the limits with
   Strict, never the column the rows are sorted by, and they come back
   when the window is wide enough again; only then does the name narrow
   (rule 4, mitcad#6031). A column that is shown keeps its header's room.
   A formula cut all the same loses its middle, not its end
   ("XLOOKUP(Sys…Socket_Top)"), so that the name it
   ends with stays in sight, and is whole in its tooltip. A column of row
   buttons has a header too: the buttons' icon, its tooltip saying what
   the buttons do and why some are dimmed.
7. **Read-only text beside a name** (mitcad#5756). What a row's name
   stands for elsewhere (Edit Parameters' `from Tube_Diameter` beside a
   driven dimension of a linked projection) is drawn in the name's cell
   after the name, a gap of two spaces between them, in `TextSecondary`,
   cut at its end with "…" where the cell ends and left out when the name
   alone fills the cell; the cell's tooltip says it whole in a sentence.
   It is not part of the name: the rename editor holds the name alone, and
   sorting and the name's search read the name. The column's width counts
   it in (rule 4), up to the column's most.
   The same text follows the name wherever the name is chosen or shown for
   a formula (mitcad#5898): an expression field's suggestions and fx list
   (its name column up to 55 % of the list), Edit Formula's completions (a
   one-line row: name, the text, then what it is), the view's dimension
   labels after the value; the sentence goes into the row's tooltip and
   into the help of a reference under the pointer. Choosing the row puts
   the name alone in.
