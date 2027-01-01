# Spacing and fit

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 8. Spacing

The base unit is **4 px** (logical pixels; Interface size scales them).
Spaces are its multiples: 0, 4, 8, 12, 16, 24. A hairline (0.5 or 1 px,
the line between two groups, a border) and a 2 px nudge that centers a
part inside a control are not spaces.

| Space | Value | Where |
|---|---|---|
| View margin | 12 (`FloatingLayout::kMargin`) | between the window's or view's edge and every card and bar |
| Card gap | 8 (`FloatingLayout::kGap`) | between two cards, a card and a bar, the drawing's column and its card |
| Panel padding | 8 (`kPanelPad`, `Ribbon.cpp`) | inside the toolbar panel's card around its rows |
| Workspace block gap | 8 (`kPanelBlockGap`) | between the workspace block and the card beside it |
| Group spacing | 4 + the one-pixel line + 4 (`kPanelGroupSpacing`, 9) | between two groups of the toolbar panel |
| Card content | 8 at the sides and bottom, 4 under the header (`GlassCard::setContent`; 0 where the content starts with its own row) | between a card's edge and its content |
| Bar margins | 16 at the sides, 4 above and below (`GlassCard::barMargins`) | around a bottom bar's one row |
| Row spacing | 4 | between the controls of one row (tabs, chips, small buttons) |
| Kept apart | 12 (`kKeptApartGap`, `app/framework/UiSizes.hpp`; at least this at every Text size and Icon size) | the one exception to the row spacing (mitcad#4622): between Finish Sketch and Cancel Sketch, in the Sketch Palette's and the 3D Sketch Palette's footer (`sketch::finishButtons`) and between their toolbar buttons (`CommandDef::spacedApart`, `Ribbon::spaceApart`), so that a click meant for the one does not land on the other; the room is no hit area of either |
| Top bar spacing | 12 | between the top bar's groups |
| Preferences group inset | the style's layout margins at the sides and below; above too in the Settings window's pane, none under a dialog group's title (`insetPreferencesGroup`, `app/framework/PreferencesPageLayout.hpp`, mitcad#2561) | between a Preferences group's frame and contents that would otherwise reach it (Navigation's tabs); a group whose contents are a form keeps the form's own margins, which are the same |
| Preferences page height | at most what lets the dialog, and the macOS Settings window, open 690 high, what a 1366 x 768 screen shows below a title bar and above a taskbar (`PreferencesPageScroll`, `kPreferencesFitHeight`, `app/framework/PreferencesPageLayout.hpp`, `SettingsWindow::setMostHeight`, mitcad#25, mitcad#3285, mitcad#4770) | each page of the Preferences dialog and each pane of the Settings window in a scroll area of its own: a page taller than that scrolls up and down, never sideways, instead of growing the window; a new row never needs another to move |
| Preferences page width | the page with the window around it at most 1366 wide in the largest system font a supported platform uses (macOS's; mitcad#4770: the Display pane made the Settings window 1498 wide) | a row of several controls stays well within it (about 1000 px on macOS from the field column); a control that would make a row wider goes in a row of its own under it, as Compact view, Show hints in the message band and Always show corners in drawings do |
| Preferences settings side by side | 12 px between two settings of a row (`kPreferencesSettingGap`, `app/framework/PreferencesRowLayout.hpp`, mitcad#8166) | in the dialog, a row too wide for the window puts its later settings on lines of their own, a label goes above its field, and the least width of the window is what the widest single setting or the button row needs, measured, not a fixed number |
| Printed rule | 4 pt under the rule (`kRuleGap`), the rule 0.25 pt (`kRuleWidth`, `app/build/ListPages.cpp`) | between a printed list's column header and its rule, and the caption or row under it (mitcad#2096, mitcad#2116); a printed list is laid out in a fixed 1200 dpi reference scaled to the device (`kReferenceDpi`), so the PDF and the print break the pages at the same rows and give the columns the same widths (chapter 6, "On paper the name keeps its room too") |
