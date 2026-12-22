# Corner geometry

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 9. Corners

Two radii, both in `app/framework/UiSizes.hpp`:

- **`kCardRadius` = 10 px**: every card and bar. The top bar's pills
  (the history pair, the menu, the indicators, Boost development), the
  toolbar panel's card and its workspace block, the side cards
  (Browser, Drawings, Render's cards), the bottom bars (the timeline,
  Render's Shots bar), the navigation bar, the Docked panels
  (`panel::kRadius`) and the Start page's backdrop. `GlassCard::kRadius`
  and `CapsuleFrame`'s default are it. A bar lower than 20 px takes half
  its height (it never draws more than half its height).
- **`kControlRadius` = 6 px**: everything inside a card or bar: buttons,
  chips, tabs (the toolbar panel's and the Docked toolbar's segmented
  and pill tabs), a group caption's highlight, search and text fields,
  the command panel's toggles, tiles and selection button, a result box,
  a hover or press highlight, a small badge, a selected row's band
  (`panel::kRowRadius`, `GlassCard::kBoxRadius`).

No card, bar or control draws a radius of its own: it takes one of the
two. A circle (a status dot, the comment pins) is not a corner.

A card's content paints no square page of its own inside the card's
rounded corners: a scroll area in a card is see-through, the card's
material showing through its viewport and page (`GlassCard::setContent`
makes them so; a page set into one later is made see-through after
`QScrollArea::setWidget`, which fills it), and the Start page's content
shows its backdrop's surface, kept within the backdrop's rounding
(`start::kContentPadding`, `start::contentInsideRounding`).

A scroll bar in a card paints no track either (mitcad#5571): the card's
material shows through it and through the corner between two bars. Its
handle is a rounded bar of the text color, about a third opaque (more
under the pointer and while dragged), inset across the bar, with half its
width as its radius; its arrows are small triangles on no fill, with the
hover tint of the control radius. The bar stays inside the card's
margins, so that the card's rounded corners stay the only ones. On the
Browser's Rows background, where no card is behind the rows, the bar has
a box of the card's material of its own, with the control radius, as each
row does. This is drawn by the application's style for every Floating
card's scroll bars (the Browser, Configuration, the command panel, the
tool cards; `IconSizeStyle`, `kCardMaterialProperty`, which `GlassCard`
sets); a style whose bars are transient (macOS) keeps its own, and over a
platform style other than Qt's portable one the bar keeps the style's
handle and arrows, without the track.
