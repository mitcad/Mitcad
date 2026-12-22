# Window and controls

## Commands and menus

Put design work on the toolbar, including access to the libraries used by
the design. Put application settings and library sources in Tools. Keep
one command home and reuse its definition for intentional secondary entries
on another tab, in a menu or in search.

Keep one top bar, toolbar and bottom bar per workspace. Use grouped
icon buttons with captions on the toolbar. Keep loose text, text chips and
drop-down fields off the toolbar panel. Keep toolbar height stable across tabs.
Collapse groups and use overflow when space runs out. Preserve hidden commands in search. Keep tighter
arrangements that sacrifice standard spacing behind Compact view.

Offer actions relevant to the selection. Keep frequent actions at the top
level and group rarer ones in named submenus. Avoid a one-entry submenu.
For common body, face, component and root menus and the single sketch line
or dimension menu, keep at most 36 top-level entries excluding separators.
Check that the actual menu fits the screen in one column.

## Lists and trees

Use `panel::setCompactIndentation` at creation. Choose Tree for nested
levels, GroupedList for one level below headings and Flat for plain rows.
Keep names readable before secondary details. Keep extra information out
of rename fields. Use shared row painting for hover and selection. Ensure
keyboard users can identify the current item.

A closed drop-down must not change value on wheel scrolling. In dialogs
and cards a spin box or slider must have focus before a wheel can change it.

## Visual style

Use the shared 4 px spacing grid, card and control radii, font metrics and
scaling helpers in `UiSizes.hpp`. Let larger text or icons increase the
space they need. Align cards with the view margins. Limit framing to the
surface that groups related controls.

Use `ColorRole` and the shared theme for UI colors. Choose the role for its
meaning and actual background. Use the shared accent for the primary
action and current choices. Reserve status colors for status in controls.
Keep text at 4.5:1 contrast and indicators at 3:1 on their applicable
surfaces. Check translucent surfaces over the view.

Use one recognizable icon per meaning. Reuse it across entry points.
Follow the license policy for approved third-party marks.
Use original line icons from the shared SVG set, with matching stroke,
scale and role mapping. Use the action role for an add mark. Inspect the
rendered icon at its displayed size against its actual background.
