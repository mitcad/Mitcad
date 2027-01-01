# Layout stability and pick lists

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 7. Principles

Floating and Docked share visual language and keep their own panels.
- **The model is the picture.** The chrome is quiet: neutral card
  material, one accent color, no decoration. Color in the chrome means a
  state (chosen, focused, a status), never ornament.
- **One of each.** One top bar, one toolbar panel, one header per card,
  one bottom bar, one corner radius for every card and bar. Avoid
  competing duplicates. Commands can have secondary entry points.
- **Nothing moves by itself.** Switching workspaces, tabs or stages never
  moves the cards or the view: the panel and the bottom bar keep their
  heights, the cards their places.
- **Task first.** A workspace, a stage or a card shows what its task
  needs, in the order the task runs; settings come in context, not as
  rows of their own.
- **Compact view behind its preference** (the maintainers, 3.12.2026,
  mitcad#3093). A wish to fit more on the screen by packing the chrome
  tighter at the cost of the design (a card or the toolbar panel cut
  around another control, a control moved out of its place, gaps, rows
  or margins below these chapters' values) goes behind **Compact view**
  (Preferences › Appearance, a check box, off by default) and is described
  with it here; the default layout keeps the design at every window
  size. Packing that does not harm the design needs no preference and
  belongs to the default.
- **A click takes what is drawn; a press held still lists** (the
  maintainers, 3.12.2026, mitcad#3175). Wherever a click picks something
  (the 3D view, sketch editing, a drawing's annotation tools), a plain
  click and its hover take only what the user can see there: in a
  drawing, the view's visible lines and their ends, its circles and arcs
  (whose center a dimension measures to), its center marks and center
  lines, and hidden or tangent lines only where the view shows them;
  never a point it does not draw (a hole's center without a center mark,
  a hole's rim point, a seam's point). A round face seen from the side is
  taken (by its axis or its outline) only where the view draws one of its
  outlines, hidden ones only with hidden lines shown: a rounding the part
  hides is not taken by a click on its axis under its undrawn tangent
  edge (mitcad#3615). Where the view draws a straight edge along a round
  face's axis (a rounding's tangent edge with tangent edges shown), a
  click there takes that edge; a radius or a diameter still takes the
  face. A left press held still for the
  shared pick-list time (`kPickListHoldMs`, `app/view/PickList.hpp`) where
  several things lie within the click's reach opens the pick list
  (`view/PickList`): every one of them, the undrawn ones too, nearest
  first, each in words that tell them apart (*Center of Hole1*, *Rim
  point of Hole1*, *Seam point of Hole1*; from a dimension's first pick
  a round's *Tangent near point of Hole1* and *Tangent far point of
  Hole1*, the words of the Dimension tool's right-click menu, *Tangent
  Near* and *Tangent Far*, in sentence case, mitcad#4285); a row chosen is taken as the
  click's pick, Esc or a click elsewhere closes it, and the press's
  release clicks nothing. A point an annotation draws rather than the
  model is named by the tool that drew it in its Title Case name, not by
  a body (*Intersection of Edge Extension*: where the lines of an Edge
  Extension of two edges cross, which a dimension picks, mitcad#4117;
  *End of Center Mark* and *End of Centerline*: the outer end of a center
  mark's line and an end of a centerline, mitcad#4289). Where a detail
  view's circle cuts an edge is *Detail boundary point of Body1*
  (mitcad#4411). Where two edges the view draws cross (mitcad#4626) the
  row names both by what they are, *edge* or *circle* (an arc too), and
  their bodies, once when both are of one body (*Intersection of edge and
  circle of Body5*, *Intersection of two edges of Body5*, *Intersection
  of edge of Body4 and circle of Body5*); rows with the same words (the
  two crossings of one edge and one circle) are told apart by the point
  the hover marks with both edges.
  Where only one thing lies there and a click
  takes it, the held press stays a click. Hidden points are reached this
  way, not with a modifier key: Shift and Alt place a drawing dimension
  freely (mitcad#1362), and *Modifiers in a running tool* (chapter 3)
  rules out Alt and Ctrl.
