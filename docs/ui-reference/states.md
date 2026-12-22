# Interaction states, focus and wheel handling

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 17. States

| State | Look |
|---|---|
| Hover | on a button, tab or chip a translucent tint of the text color (about 8 %) of the control radius; on a row or a cell `HoverFill`, its text in its partner `Text` of the same theme, both chosen by the surface the row is drawn on (its first ancestor with an opaque window, never a translucent tint, whose mid gray reads as light; a box around such rows is painted, not a style sheet, which would fix the palettes under it; mitcad#4674); in the 3D view, the sketch and the drawings `Hover`. A button's hover ends when its menu closes with the pointer off the button (an entry chosen below it, mitcad#2061) |
| Pointed from the view | a command panel's row whose value the handle under the pointer in the 3D view drags (mitcad#3833): the row hover's `HoverFill` of the control radius behind the row's label and field, Qt and AppKit alike, while the pointer is on the arrow with no button held; the arrow's tooltip is the field's label as the panel shows it, one line. It never moves the keyboard focus, a field's text or selection, a folded section, the scroll position or the panel's size; a row not shown keeps its state and only the tooltip shows. A press, the wheel, leaving the view, or the handles hidden or gone end it |
| Pressed | the same tint, stronger (about 14 %) |
| Disabled | the palette's disabled text color (further from `Text` than `TextSecondary`) and the icon's disabled form; no fill |
| Checked / chosen | the accent: a filled rectangle (the shown tab: the toolbar panel's, and the active design's in the top bar, mitcad#2426), an outline (a toggle) |
| Taking picks | a command panel's selection button whose input the next click in the view goes to: checked (the accent fill, with its text in `AccentText`) and, in words, *Selecting…* (empty) or *Selecting… (2 selected)* (its own text in brackets; *Selecting… (2)* or *Selecting…* where the button's room is shorter: the state never moves a row or grows the panel); only one button at a time, the others their own text (*Select*, *None*, the count); its accessible description says it takes the picks. The button's room is never less than *Selecting…* alone needs, in both states: a row too narrow for it has its field under its label (mitcad#5732). The same look in the Floating card and the Docked panel, whose platform-styled button draws the accent fill itself while it is checked (mitcad#5732). Qt and AppKit alike (mitcad#3541) |
| Edited in the 3D View | a command panel's value whose value editor is open over the 3D View (a clicked arrow or ring, mitcad#3828, or the first key typed into a value field the panel gave the keyboard while its value has an arrow or a ring in the view, mitcad#4142): the field's label (with its parameter's name, *Distance (d4)*) in the accent and underlined, its weight and width as they are, so that no row moves; only one label at a time, plain again when the editor closes. The editor itself is a value field over the view (light, the selection's border, the error border while its text is no value), placed beside the handle's knob, out of the panels floating over the view and off the value boxes, inside the view, wide enough for an expression at the text size in use. Qt only: the AppKit frontend is not built (mitcad#3828) |
| Dragged in the 3D View | an arrow or a ring of a command panel's value whose field may take the keyboard, while it is dragged (mitcad#4638): the value as the drag gives it in a read-only box at the knob, where the value editor would open (above the knob, else below or beside it, out of the panels floating over the view and off the value boxes, inside the view), light with the selection's border, following the knob, no step buttons; a handle with a value box of its own shows only that box. The value editor open as its own handle's drag begins stays open instead, its text following the value, and has the keyboard again with the text selected after the release; one box at the handle, never two |
| Selected row | a band of the accent (`Action`, translucent) across the row's whole width, of the control radius, inset 2 px; also in a popup's list (the parameter suggestions), where a hovered row takes `HoverFill`, so that hover and selection differ |
| Highlighted row of a pop-up list | the selected row's band, the row's text in its usual colour: every drop-down's list (a combo box's, editable or not), a completer's, a list in a pop-up window (Command Search) and every menu's, context menu's and submenu's (mitcad#5565), in both themes and layouts; never the system's highlight colour as a square band (mitcad#2084) |
| Selected text | the palette's `Highlight` and `HighlightedText` (the accent with `AccentText`) in every field, also a field over the view (the sketch's value fields, in their light values, or their dark ones with *Dark value fields on a dark view* on a dark background, mitcad#5162); never `HoverFill` |
| Selected object | `Select` in the 3D view, the sketch, the drawings, the pickers and the Timeline |
| Focus | Show keyboard focus independently of flat styling. Keep a preference link in the Tab order. |
| Error, warning | the level's border, fill, icon and word ([Messages and severity](severity.md#outcomes)), never the color alone |
| Suppressed, rolled back | the object at one opacity (`kStateDimOpacity`, 0.35), not another hue |
| Context geometry | geometry shown around what is edited, not part of it: an inactive component while another is active (mitcad#420, when *Ghost inactive components* is on), the assembly around a design edited in place (mitcad#2353, always). In the 3D view it is drawn as a ghost: bodies see-through in their own color, lines, points and planes pale (`OcctViewer::ActiveScope`), still pickable and measurable; what is edited is drawn as usual. It has no Timeline row; the Browser shows it as read-only where it shows it at all |
| Set aside | geometry kept in sight for orientation but not to be used now, where picking it would be a mistake: the root's origin while another component is active whose occurrence moves or turns it (mitcad#3322), whose planes the model would read as the active component's own. In the 3D view drawn pale as context geometry, always (not only with *Ghost inactive components*), but not pickable; the one to use instead (the active component's origin) drawn as usual where it is. In the Browser its rows gray (`TextHidden`) and not selectable, their tooltip saying how to use them (activate the root); a folder's light bulb still works |

The selected row's band is painted by one function,
`paintRowBand` (`app/framework/WindowStyle.hpp`): the panels' trees call
it from their delegates, and the application's style (`IconSizeStyle`,
which wraps the platform's style at every Icon size) calls it for a
pop-up list's highlighted row, so no drop-down or completer needs a
delegate of its own. The unit test `popup_list_rows` (app.unit) paints
such rows with the palette's highlight set to pure red and fails on any
red pixel, an edge the band reaches or a square corner. A menu's
highlighted row is the same band through the same style (mitcad#5565),
checked by the unit test `accent_highlight` with an orange highlight. The
palettes the platform gives (the application's, and the ones Qt's GTK
theme gives menus, text fields and item views) take the accent as their
Highlight, HighlightedText and Accent through the same style
(`setAccentHighlight`), so that selected text, a focus ring and a slider's
filled part use the shared accent on all platforms. A table drawn
by a tree view (Edit Parameters' rows, a group's and a parameter's; the
Property Sets window's rows, a level's, a set's and a property's,
`browser/PropertyTable.hpp`, mitcad#5606, checked by the unit test
`property_table_band`) calls
`paintTableRowBand` from its `drawRow`, which also turns the style's
highlight off for every column's delegate (mitcad#2727), and every
column of it (its default delegate too) paints its cells through
`TableCellDelegate`, without the selected state, so that a style that
fills a selected cell and colours its text in colours of its own, not
the palette's, cannot hide a row's text under the band (mitcad#2955;
`control_contrast` in app.unit checks it on such a style), and without the
focus state, so that the current row, selected or not, has no square
frame or fill of the style's across it (mitcad#5611: Edit Parameters'
first group row framed in grey while nothing was selected). A table of
cells (a `QTableWidget`, which has no `drawRow`: the Annotations window's
rows, mitcad#5620) is a `BandTableWidget`
(`framework/BandTable.hpp`): it paints the selected rows' bands under its
cells before its own painting, across its columns so that the band
scrolls with them, draws its cells with the style's highlight
transparent, and paints every cell through `TableCellDelegate`, so that
a cell's icon (the Annotations window's Color swatch, Auto's two inks
and its frame) is drawn as on an unselected row, and without the focus
state, so that its current cell has no square frame of the style's
either: the current row shows as its band once selected, which the arrow
keys do as they move (mitcad#5691); the unit test
`annotation_table_band` checks it with a pure red highlight, on a
style with its own selection colors and, focused, on a style that frames
the current cell in red; a grid's
selected tile (the component picker, Insert from Library) is the same band
behind the whole tile, with its name in the text colour
(`library/PartGridLook`), and so is the selected row of the Groups list
beside it (`GroupListTree`, the same table band and cell delegate; the
unit test `part_grid_look` paints it with a pure red highlight and a
red focus frame and fails on any red pixel or a square corner). A plain
list in a card or popup (the parameter suggestions; Measure's History,
mitcad#5668) has `stylePanelListRows`'s `PanelListRowDelegate`
(`app/framework/WindowStyle.hpp`): the selected row the band, a hovered
one a band of the same place and radius in `HoverFill`, the style's own
selection colours transparent, the style's row height; the unit test
`measure_history_band` checks the band's rounded, inset corners in both
themes with a pure red highlight.

A drop-down option's picture that stands for text (a font's "Ag" sample
in Edit Text, mitcad#2758) is a mask drawn in the colour of the text
beside it (`maskIcon`, `InputDef::choiceImageMask`; a template image on
macOS), so it reads as the label does in both themes, on a highlighted
row and after a theme change; never a fixed grey. A picture with colours
of its own (a material's swatch) keeps them. Such a picture is a line
high (24 px) where the option's name must stay readable beside it.

A drop-down that opens a searchable picker (`PickerComboBox`: every panel
choice with `withChoicePicker`, such as Send to Slicer's Printer and
Process, and the Make card's Printer, Process and Material) changes its choice only in the open picker: the
wheel over the closed field scrolls the panel or card under it, the keys
that would step a closed drop-down (the arrows, Page Up, Page Down,
Home, End, typed text) do nothing, Space, F4 and Alt+Down open the
picker. Its options may be actions (New process…, Edit processes…), and
the pointer passing over a field must never run one (mitcad#2924).

The wheel never changes a closed drop-down of a panel's choice row
either (mitcad#3593): it scrolls the panel or card under the field, and
the choice changes only by a click in the open list, the keys of the open
list or a choice button. A wheel turned to zoom the view while the
pointer passed over a floating card stepped Extrude's **Extent** from
**Distance** to **To Object**, which took the distance's arrow away. The
open list still scrolls with the wheel.

The same rule applies to closed drop-downs in dialogs and other cards.
The wheel over a spin box or slider there steps its value only while the
control already has the keyboard. Click it or reach it with Tab before
turning the wheel. Otherwise the wheel scrolls the page or card without
changing the value or taking focus.
