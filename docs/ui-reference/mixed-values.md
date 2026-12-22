# Totals and editing several items

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

> Proposed or unsettled choices here are local observations pending review.

15. **Totals** (mitcad#4624, proposed for the maintainers to confirm). A
    value that adds up several picks is *Total* and the quantity in
    sentence case, as Measure's *Total length*: *Total length*, *Total
    area*, *Total volume*, *Total mass*, never *Total Length* or *Sum of
    lengths*. Where the selection has two kinds of things with the same
    quantity, the line says which it adds: *Total area of faces*, *Total
    area of bodies*. A total that misses a value says so (*Total mass:
    unavailable (a body has no material)*); a component of several
    materials is *Mixed*.
16. **Several selected items** (mitcad#5471, proposed for the maintainers
    to confirm). A panel that edits several selected items at once uses
    the single item's row names and controls. A value they share is shown
    as for one item. Where they differ, the row is blank: a drop-down has
    nothing chosen, a text field is empty with the placeholder *Varies*,
    a button that names the value says *Varies*, a check box is partly
    checked (a click checks it), and a row of icon buttons has none
    checked. A blank row changes nothing until a value is chosen or
    typed. The panel shows only the rows that every selected item has
    (a drawing selection's *Color*, mitcad#3188, older, also when only
    some take a color, and sets those; its *Text Color*, mitcad#5680, the
    same for those that write a text).
