# View interaction

## Picking

In the 3D view, sketch editing and drawing annotation tools, let hover and
a plain click agree on the visible target. A dimension may derive a center
from a visible circle. Only offer hidden or tangent lines as direct targets
where the view displays them.

Use the shared pick list for ambiguity. Holding still over multiple candidates
lists them nearest first, including otherwise hidden candidates. Describe
each by kind and owner. Preview the candidate on hover. Escape or clicking
away dismisses the list. Releasing the original press must not click again.
Preserve the specific selection modes of 2D drafting.

With no tool running in the 3D view or a sketch, Ctrl-click (Cmd-click
on macOS) and Shift-click toggle membership. In a running command follow
the active input's selection policy. A plain click replaces a single pick.
Reserve Ctrl-click for a supported set or chain and keep Shift available
for the tool.

## Manipulation

Draw a handle only when it can be dragged. Give a direction marker a caption
and a distinct appearance. Keep handles clear of one another and make a
drag update the corresponding field. Hover may identify that field without
changing focus, selection, layout or scroll position.

Use view roles for hover, selection and handles. Keep preview operations
distinguishable from error messages, including the red cut preview. Keep
context geometry that can be picked distinct from geometry excluded from
the current operation.

## Placing a component

A component goes to a place by a click, never by the pointer alone. While a
tool waits for the place, moving the pointer only highlights the face, edge
or axis that a click would take. The component stays where it is shown, and
so do its size, end, direction and the panel's lines. After a click it moves
only by the next click, a field or a handle.

This holds for every tool that places a component, new or changed, also when
a ticket, an example or another application shows a component that follows
the pointer. The one exception is the cells of a grid or a board in Place
Component. Do not add another one without the owner's own words for it; a
ticket's Wanted list is not enough.

## Input ownership

Keep navigation and selection modifiers available. Respect the configured
navigation scheme. A tool's plain-letter view key applies only over the view
outside text entry, dialogs and menus. Expose it in the control's tooltip.
Respect the keys of the focused widget. A preview update must not reset the
camera or replace the user's last valid placement with an arbitrary origin.
