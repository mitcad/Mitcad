# Icon rendering and exceptions

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 11. Icons

- Line icons from the SVG sources in `app/icons` (`themeIcon`; MitCad's
  own drawings, MIT): 24 × 24, a dark outline of 1.3, blue solids,
  the action's mark (a plus, an arrow, a turning arrow) in the theme's
  action blue (`Action`, #1a6ee0 / #5aa2ff), drawn for the
  backdrop they stand on (`IconBackdrop`); one stroke weight across a
  row. An add command's plus (`add`, `new-design`) is the action's mark
  (source #e07b1a, the `Action` role, drawn in the action blue), never the
  success's green or another status hue
  (mitcad#5576, "4. Colors" rule 1; `app/tests/icon_colours.cpp` finds every
  plus an icon draws and refuses a status colour on it). A command without an icon gets one drawn in this style, never
  third-party art.
- **Colors are roles** (mitcad#230, mitcad#5605): every color of a
  source stands for a role (`IconRole`, `app/framework/Icons.cpp`) drawn
  in that role's color of the theme, not as written. The sources draw
  the action's mark in orange (#e07b1a); the app draws it in the action
  blue, so that a reviewer judges an icon by the app's picture, not by
  its source. The only warm colors an icon shows are the construction
  amber (planes, construction lines, measuring) and the warning's yellow;
  the status colors that keep their own color are a blue (#2a5cc0)
  and a purple (#8a3cc8), none of them warm (`app/tests/icon_colours.cpp`). A new
  source color gets a role, or is added to that list in the test.
- **A mark over a shape** (mitcad#3474): the dark theme draws the white
  (hollow) fill see-through, so a mark, a badge or a card drawn over
  another shape (the information mark, a shield, a front card) does not
  hide it there. The shape under it ends at the mark's outline (its path
  cut where the mark sits, the cut lying under the mark's own outline),
  so that no edge shows through on either theme.
- **Sketches** (mitcad#2785, GitHub mitcad/Mitcad#715): a sketch is told
  apart from the solid features by its hue, so that it is found in a long
  timeline, and by its shape with the colours muted. The sketch pencil is
  drawn in the sketches' violet on the commands and the features alike
  (owner, mitcad#2869): Create Sketch (`sketch`, `sketch-locked`) is the
  violet pencil over a pale plane, and a 2D sketch feature in the timeline
  strip, the History list and the Browser (`sketch-feature`,
  `sketch-feature-locked`; `featureIcon`) is the same drawing; a 3D
  sketch feature (`sketch-3d-feature`, `sketch-3d-feature-locked`) a
  route rising out of the plane, drawn by the same pencil; the 3D sketch
  command's pencil stroke (`sketch-3d`) is violet too. Finish Sketch keeps
  its check over the plane (`finish-sketch`, no pencil).
  The pencil is the icon role `SketchAccent` (source #a040d0): violet,
  #922fc0 / #dc80ff (one hue: the dark theme's a clear, fully saturated and
  lighter violet, never a greyed one), at least 3:1 on the surfaces and the
  hovered fill, at least 45° of hue from the action's and the selection's
  blue, the construction amber, the status hues and the search's teal. Its
  strength is the blue pencil's (`Pencil`), so that the Sketch button sits
  calmly beside its neighbours: the outline solid, the fill the violet at
  25 % / 35 %; its strokes have the common 1.3 weight (no width of their
  own above it). The plane under it stays the pale surface (`PaleSurface`,
  #dbe7f7) with the common outline, never a violet sheet, and no drawn
  contour or end points. No other icon uses the violet (the sketch
  editor's idle pen pointer is the same sketch pencil, "4. Colors",
  mitcad#3609); the pencil of
  other commands (Edit, Save As) stays the blue `Pencil`, and the sketch
  tools inside a sketch keep the sketch blue (`Sketch`). The pencil leaves
  the lower right corner free for the lock and the Browser's status badge;
  the timeline's badge (upper right) may cover the pencil's back end, and
  its tip and the plane stay in sight.
- **Exception** (owner 21.11.2026, mitcad#2159): the top bar's Discord
  pill (`DiscordButton`) shows Discord's official logo mark in white on
  Discord's blurple, unchanged, as Discord's brand guidelines allow for
  linking to a Discord server (`third_party/brand-marks/README.md`). No
  other button, menu entry or command shows a third-party mark; the Help
  menu's MitCad on Discord keeps MitCad's own `community` icon.
- **One icon, one meaning** (mitcad#3342, GitHub mitcad/Mitcad#1123): an
  icon stands for one action or one thing. Two commands share an icon
  only when they are the same action or act on the same thing (Home,
  Set Current View as Home and Reset Home; a sketch tool and its Edit
  command; the libraries' dialogs), never because their names sound alike:
  the sketch's Project (`sketch-project`), Project Again
  (`sketch-project-again`), Clean Up Projections
  (`sketch-clean-up-projections`) and Clean Up Stale Projections
  (`sketch-clean-up-stale-projections`) are four drawings of one family
  (the sketch plane and the projected curve, each its own shape above it),
  and `project` is the project symbol only (a folder holding a design's
  body: the project indicator, the project lists). A related command
  keeps its family's drawing and changes the part that says what it does
  (Stop Recording is Record Macro's page with the stop square; Insert
  Points is Insert DXF's plane and arrow with points). The part that says
  what it does is large enough to tell the family apart at 16
  (mitcad#5503): Insert DXF, Insert SVG and Insert Points draw their
  drawing's outline, curve or points above the plane, not on it; Insert
  Component, From an Open Design…, Component from Web… and Insert Board…
  keep Insert Component's arrow beside a block, a design's window, a
  globe and a circuit board. Commands that write different things keep
  the action's mark and draw the thing they write (mitcad#5573): Export's
  arrow out of a box (in the action blue), a design's page with a block (Save Component
  as Design…), one joined body (Save as Single Body…), a tool holder, a
  fixture and a mesh; a thing's bare drawing (the component's box) stays
  the thing's, and a command acting on it adds its action (New
  Component's plus, Move to Component's arrow in). A view command other
  than Fit does not draw Fit's corner brackets (mitcad#5602): Zoom to Scale… is the zoom's magnifier with a
  length above a ruler. A family's part that says what it does is large,
  not a middle of a few pixels at 16: Pose Component… is the component's
  box with Move's arrowheads at the edges, Move/Copy the cross of
  arrows. A linked design's Show as Envelope… and Show All as Envelope…
  draw the Envelope's light skin (`envelope`), the thing they show, and
  Show in Full beside them keeps the component's box (mitcad#5620). A newly added command is checked against the commands beside it
  in its menu, not only against the reviews' records. A command shows the
  same icon wherever it is offered: a menu that adds an entry of a command
  directly (the Browser's and the timeline's context menus) takes its key
  from where the command's definition takes it
  (`app/sketch/ProjectionIcons.hpp`), and a Start page tile or a banner
  uses the command's or the thing's key. A Start page row that runs a
  command (Resources) takes the command's name and icon from its
  definition, so that one command has one name in the menus and on the
  page (mitcad#5576, `app/files/StartResources.hpp`); only its dim line is
  the page's. The quick actions' tiles at the top of the page draw their
  commands' icons too (`startActionIcon`, mitcad#5860): Open Project… is
  its command's folder, never New Project…'s folder with the plus (an add
  mark on a command that opens); New Design alone draws the thing it makes,
  a design's page with the action's plus (`new-design`), where its command
  (Quick New, the top bar's +) is the bare plus. They take their commands'
  names as well (`startActionName`, mitcad#5913): **Open…**, **Open
  Project…** and **Import…**, as the menus name them, with the page's dim
  line under each; New Design is the named exception and keeps the page's
  name, as it shows the thing it makes, not its command. With the colours muted, the
  outlines of icons that can stand side by side stay apart at 16, 24 and
  30 (`app/tests/distinct_icons.cpp`). The review and its record:
  [app/COMMANDS.md](../../app/COMMANDS.md), "One icon, one meaning", and the
  decisions on the icons it noted for a later look (mitcad#3440), "The
  icons noted for a later look": a key named like a thing (`web`, the Web
  feature) is not another command's because of a word in its name (Web
  Viewer…, User Guide).
- The thin outline (mitcad#2092): the toolbar's buttons (Floating and
  Docked, a collapsed group's too) and the timeline draw the sources'
  outline at half its width, 0.65 in the 24 grid (`kThinOutlineWeight`,
  applied when the icon is drawn, `themeIcon`'s outline weight); the
  action, sketch, construction and status strokes keep theirs. The
  Browser, menus, the top bar, cards and dialogs keep 1.3. A command
  button draws `commandButtonIcon`; its action keeps the 1.3 icon for the
  menus and the command search.
- A dashed outline that stands for a shape (the Envelope's hull) still
  reads as that shape at 16 (mitcad#5939): a few long dashes, one around
  each corner, with gaps of at least one pixel at 16 in the middle of the
  sides, not a short dash pattern, which breaks into loose dots there.
  Its corners lie on pixel centres at 16, and the gaps of its straight
  sides on whole pixels (`app/tests/distinct_icons.cpp` checks the
  Envelope's hull at 16).
- Sizes are `uiIconSize(n)` so that Icon size scales them: **30** on the
  Floating toolbar panel's buttons (`kMacIconSize`) and **32** on the
  Docked toolbar's (`kIconSize`), **24** in the timeline's 28 cell,
  **18** in the top bar and the card headers' small buttons, **16** in
  rows, chips and pills, **14** for marks inside a control (a ˅, a ×).
- A toolbar button is its icon with 3 px around it (`macButtonSize`,
  `classicButtonSize`: 36 and 38 px); other buttons keep 5 px around their
  icon (the top bar's). An icon never touches its button's edge.
- **The close mark** (mitcad#2182): a button that closes or dismisses
  what it stands in (a card, the message band, a row) shows the shared
  close mark `dismiss` (`app/icons/dismiss.svg`, a thin × in the outline
  role), never a text glyph (×, ✕): 16 at a row's button, on the cards'
  flat small button (`setFlatCardButton`, 24 × 24, its hover and pressed
  tints), centred vertically in its row. `close` is Close Design's
  document, not this mark. The Docked panels' title buttons draw the same
  × themselves (`TitleButton`).
- **A body's kind** (mitcad#4534, GitHub mitcad/Mitcad#1472): a body's
  row (the Browser's Bodies folder, its folders, construction and
  selection sets) shows what the body is made of, by the `bodies` query's
  `kind`: `body` (the blue cube) for a solid, `surface-body` (one curved
  sheet without thickness) for a surface body, `mesh-body` (a lump of
  flat triangles) for a mesh body, in the cube's blues and outline, told
  apart with the colours muted (`app/tests/browser_body_kind_icons.cpp`).
  Where a row means a body in general (the Bodies folder, Body Cycle, the
  Parameters dialog's body heading, the Configuration bindings page) it
  keeps `body`.
- **The faces on the dark theme** (mitcad#5604): the faces keep the
  light theme's order of contrast with the outline. The top face
  (`TopFace`, #c9ddf6), white on light, is on dark the faint tint of the
  hollow fill (#f0f6ff at 10 %), nearest the backdrop; the pale surface,
  the side face and the far side come nearer the light outline in that
  order. Flat shapes seen from the front (a screen, a window, a speech
  bubble, a page) use the top face's fill, so the outline and the marks
  over it (the action's blue, a graph, a bubble's dots) keep at least
  3:1 against it on the dark surfaces, and a solid keeps its depth from
  its side faces (`app/tests/dark_icon_fill.cpp`).
