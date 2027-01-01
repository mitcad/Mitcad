# Component controls, variants and row appearance

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**A configurable component's gear** (mitcad#2778). The row of a
component that has options to change ends with a gear button, the
`settings` icon at the row's icon size, after the name and the row's
other parts after it (the Activate radio button in Classic, the Make
marker, the fx badge), a gap before it. It shows while the pointer is
over the row and on the selected rows, and its place is kept on the row
whether it shows or not, so that the name is elided as far as with it and
nothing moves when it comes. Its tooltip is *Edit Options*; a click opens
the component's options as a tool card (Edit Options, [Cards](cards.md#14-cards)),
as the context menu's Edit Options… does, and selects nothing. Its place
is logged with the row's other parts (`Browser gear <path> at x,y`).
When the gear shows (mitcad#2865): only on a component whose Edit
Options card has fields (or says what is wrong with its values), that
is, a library part or a linked design
inserted with options whose source design has a published parameter or a
configuration option (with the rows of its table to choose); the model
says so in the `components` query's `has_options`. Any other row (a
library part or a linked design without options, a component of the
design's own) has no gear and keeps no room for one, so that its name is
not elided earlier for a button it does not have. A library part's and a
linked design's context menu still offers Edit Options…, whose card then
says why the component cannot be configured.

**A feature row's sketch buttons** (mitcad#3199). With the preferences
Show used sketches under their features and Show sketch buttons on
feature rows (both off by default), a feature row of the Features folder
ends with a button for each sketch row under it, the sketch row's icon at
the row's icon size, 12 px after the row's other parts (more than their
4 px gap, so that a click meant for the row does not hit a button) and
2 px apart, whether the row is open or folded. The pointer on one tints it
faintly and its tooltip is the sketch's name with its row's tooltip. The
click the preference names (a double-click by default, as on any row, or
a single click as the other inline buttons) opens the sketch as its row's
double-click does, a right click shows the sketch row's own menu; like
the eye and the gear, a button takes its press and selects nothing, and
the rest of the row selects the feature. Where the row has no room for a
button each beside its whole name, the buttons give way to one button,
the first sketch's icon and the count in the fx badge's font, whose click
shows the sketches' names as a menu (a right click on a name, the Menu key
or Shift+F10: its menu); Alt+Down on the row shows that menu from the
keyboard. A row without sketch rows under it has no button. The places
are logged (`Browser sketch button <sketch row's path> at x,y`, `Browser
sketch list button <path> at x,y`).

**A component's variants in the Browser** (mitcad#2691). Variants of a
component (the components a per-occurrence option makes,
[parameter-forms.md](../parameter-forms.md#per-occurrence-options)) are one
component to the user: where two or more of a family's occurrences are
siblings (in one folder, or in none), they go under one row with the
component icon and the family's name, open when it first shows, where the
first of them is. The row is a heading: no eye, no Activate button, no
rename; it reads the family's name, a middle dot and how many
occurrences are under it (`Cable box · 3`), so that it does not read as
one component's row, and it is grayed while none of its occurrences
shows. Under it a row says only what tells its occurrence apart: an
occurrence that keeps the name MitCad gave it is named after the family,
numbered among the family's occurrences of one parent in their order
whichever variant each places (`Cable box:2`, not every one
`Cable box (Shelf A):1`); one the user named keeps that name. Then a
space, an em dash, a space and its per-occurrence values as `Name =
value`, joined by `, ` (`Cable box:2 — Label = Shelf A`), empty values
left out. Under the family's row, which names the family, such a row
leaves the family's name out and starts with its number, and a single
value of its own goes without its name (`:2 — Shelf A`; with two,
`:2 — Label = Shelf A, Slot = 2`), so that a narrow Browser still shows
what differs; a row alone keeps both. Its full name (`Cable box:2`) and the
values are in its tooltip; where the
room ends its text is elided in the middle, so that its number's start
and its values stay in sight. The shown name and the values are not
part of the name: a rename in place leaves them out, and one that leaves
the shown name as it was renames nothing. The family is one component to
the user, so it has one color: every variant's rows, bars, timeline band,
section caps and Component Colors take the family's first component's
color (`componentColorIndex`), the family's row its bar too; a variant
never takes a palette color of its own. A color chosen in a component's
**Color ▸** menu (mitcad#3134) is a slot of the component palette stored
with the component (its family's first component for a variant) and comes
before the automatic one in every one of those places.

**Browser row spacing** (mitcad#2513, Preferences › Browser and Timeline)
sets the rows' height in both layouts, every row the same:
**Standard**, the default, the layout's own height (Floating at least
26 px, Docked at least the panels' row height, `panel::kRowHeight`, or the
style's height when a larger text or icon size needs more); **Compact** a
fifth less, never below the icon's or the name's height plus 4 px, so
that the icon, the name, the eye and the radio button stay whole inside
the selection's band and the Rows background's box; **Comfortable** a
quarter more (`spacedBrowserRowHeight`). Only the height changes: the
parts stay centred on the row, the indentation and widths as they are. A
change applies at once in every window; the row at the top of the view,
the selection and the open folders stay. The History list has a setting
of its own, **History list row spacing** (mitcad#4121, beside Browser row
spacing), with the same three heights from the same rule for its rows
alone; each list is independent of the other, so a dense Browser and a
roomy History list (or the reverse) are both possible. The History list's
marker bar, its handle and its reach stay as they are at every height.

**A hidden row** (mitcad#1101, mitcad#4126, mitcad#4676): a Browser row
whose item is not shown (a body, sketch, construction item, component or
folder whose eye is off, or hidden with its folder or occurrence) has its
name in a grey and its item icon faded to 40% opacity, as the dimmed eye
of a row only Isolate or a hidden occurrence leaves out. The grey is the
layout's:

- **Docked**: `TextHiddenDocked` (#636870 light, #9398a0 dark), about
  2.9:1 and 2.4:1 apart from a shown name's `Text`, so that the whole
  name, not only the icon, sets the row apart at a glance (GitHub
  mitcad/Mitcad#1612). It keeps 4.5:1 on the solid panel, the window, the
  raised controls and the Rows background's box under the pointer, see
  [the checks](checks.md#5-the-checks). The native macOS rows' "dimmed" tone
  takes it too.
- **Floating**: `TextHidden` (#4c525c light, #d0d4da dark). A Floating
  card lets the view show through, and the name keeps 4.5:1 on it over
  any view background, so it cannot be dimmer: the faded icon is what
  sets the row apart most there.
- **On the active component's tint** (a hidden header of the active
  component while the highlight is on, either layout): `TextHidden`, the
  grey that keeps 4.5:1 on every component color's tint;
  `TextHiddenDocked` would not.
- **On the selection's band** (a selected hidden row, or the row whose
  menu is open, either layout; mitcad#4723): `TextHidden`. The band is
  the action blue at 30% over the panel (24% in an inactive window; with
  the Rows background 30% or 16% over the row's box), the same for every
  component palette. `TextHiddenDocked` reads only about 3.5:1 (light)
  and 3.3:1 (dark) there; `TextHidden` keeps at least 4.9:1 and 6.3:1
  and stays dimmer than a selected shown name's `Text`. Once the row is
  no longer selected its name takes the layout's grey again.

Names stay Regular in both states ([Typography](type.md#10-typography)): the
difference is the grey, not the weight. The eye is not faded: it keeps
its own on, off or dimmed state. A rolled-back or suppressed feature's
row, gray as the hidden ones, takes the same grey and has its icon faded
too; a shown sketch's construction curve, gray for being construction,
takes the grey and keeps its icon whole. The History list and the other
lists that borrow the Browser's row painting (the drawings panel) keep
`TextHidden` and their icons whole.

**The active component's highlight** (mitcad#2618, Preferences ›
Browser and Timeline › **Highlight the active component in the Browser**,
off by default). While it is on, the header row of the active component (the
root's, or each occurrence of the active component: the rows whose
**Activate** radio button is on) is tinted with its component's color,
the color of its bar, at one intensity: the color at 25% over the row's
surface (`browserRows::activeComponentTint`), so that it is a pale tint
on a light theme and a deep one on a dark theme. It is a category color
with its legend, the bar beside it, not the accent: the selection's band
stays the one accent fill. 25% is the most that keeps the names' colors
(`Text`, and `TextHidden` of a hidden component, also in the Docked
layout, where a hidden header on the tint keeps `TextHidden` instead of
`TextHiddenDocked`, mitcad#4676) at least 4.5:1 on the
tint in both themes with every component color, also under the Rows
background's hover tint. With a pre-made accessible or a custom component
palette (mitcad#3134) a color that would leave them under 4.5:1 at 25%
is tinted less, the most that keeps them
(`browserRows::activeComponentTintAlpha`); Default's colors keep 25%. Only the active component's headers are tinted,
never their folders or items. In the Docked layout and the Floating
Card the tint fills the row where the selection's band would be; with
the Rows background it fills the row's box, under the owner's mark and
the pointer's tint. A selected header shows the selection's band (or
box) instead, and its tint again once the selection moves to another
row while it is still active. The tint follows every activation, also
the new component New Component activates. Off, the rows look as before.
