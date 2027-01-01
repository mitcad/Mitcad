<!-- SPDX-License-Identifier: MIT -->
# Opacity of inactive components (mitcad#8085, GitHub mitcad/Mitcad#2128)

While a component is active, the bodies outside it are drawn as ghosts
([Inactive components as ghosts](../COMMANDS-2.md), mitcad#420). How opaque
they are has two levels; **Ghost inactive components** stays the switch for
both.

- **Global opacity** (Preferences › Browser and Timeline › Active component,
  `inactiveOpacity`, `view/inactiveOpacity`): 5 to 95 %, 20 % by default, the
  look ghosts always had. One of the `ViewSettings` (`KeyInactiveOpacity`):
  saved, shared with the other windows, exported, imported, synced and
  restored with them. A change redraws the ghosts at once.
- **Individual Opacity…** (a placed component's Browser row, In the View ▸;
  `BrowserController::editIndividualOpacity`): the component's own opacity,
  over the global one, for all its occurrences. The components nested in it
  keep theirs. **Use Global** in the dialog clears it. It is the view's
  (`OcctViewer::setIndividualOpacity`), as Set All to Transparent is: not in
  the design, not in Undo, and gone when the design closes
  (`MainWindow::resetCommandState`). Edit in Place keeps the assembly's aside
  (`MainWindow::m_inPlaceOpacities`) while the linked design is the window's,
  whose uids are other components', and Finish gives them back. It does
  nothing while the component is active or the ghosting is off, and holds
  again afterwards.

`InactiveOpacity` (`app/framework/InactiveOpacity.hpp`) holds both and is the
one place that turns opacity into transparency.
`OcctViewer::lookTransparency` reads it for the presentation, for the
comparison with what is drawn, and for `applyInactiveGhosts`, which redraws
the ghosts whose level changed. Only normal inactive bodies take it: a
command's ghosts, the Translucent style and the assembly around a design
edited in place (`ActiveScope::context`, also while a component of that
design is active) keep 20 %, and Transparent keeps Default transparency.
Picks, sketches, planes and the rendered view are as before.

Logs: `View inactive opacity: 1 body at 10%, 2 bodies at 65%` (as the
presentations have it, the faintest first) or `View inactive opacity: none`,
when that changes; `Preferences: global opacity 10%`; `Individual opacity of
Bracket: 65%` or `Individual opacity of Bracket: global`.

Tests: `tools/ui-inactive-opacity-test.sh`; with Edit in Place
`tools/ui-linked-subassembly-edit-test.sh`.
