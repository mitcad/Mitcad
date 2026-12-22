# Drawing, Chat and service cards

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

- **The Drawings card** stands in a column of its own: the drawing's bar
  and sheet start one card gap right of it, its top level with the
  drawing's bar (logged `Drawing column at x,y beside card x,y WxH`).
- **The Chat card in every workspace** (mitcad#3645): a workspace that
  shows only its own cards (a drawing, Render) still shows or hides the
  Chat card as Chat has it, at its one place on the right edge, never at
  another place and never over the workspace's controls: the drawing's
  bar, sheet and panel end one card gap left of it, Render's upper right
  card stands left of it. When the Render cards cannot fit side by side
  with Chat, Settings stacks below the stage list, with both panels
  scrolling in their own cards (mitcad#3692). Chat keeps its right edge
  and yields width if the stacked cards need it. At narrower widths it
  takes the row below Settings. The Chat button's check
  follows the card's visibility through workspace switches. The Docked layout
  likewise keeps the Chat dock where the workspace hides the model's docks.
- **An opt-in card** (mitcad#2322, the Start page's MitCad Cloud card): a
  feature that contacts a service is off until the person turns it on.
  Its card, in the right column of the Start page under Resources, says
  in a few rows with 16 px icons what it brings, in one dim line that
  nothing is contacted until it is turned on and where it is turned off
  again (Preferences), has one primary button that turns it on, and under
  it a small dim line that turning it on accepts the service's terms,
  with links to the terms and the privacy notice. The click is the
  acceptance: no tick box and no second confirmation. Once on, the card
  shows its state as a word with the success dot (never the color alone)
  and the account, with what the person has there at a glance: the storage
  as a thin bar with its words, a link to their reports with the number of
  new replies; the projects themselves are in the page's groups, not
  behind an Open button on the card. The same card material,
  header and rows as Resources, no decorative picture; where the window is
  too low for the column, the rows are left out first. Where it is still
  too low, the Resources card's rows show their titles alone, each line in
  its row's tooltip (mitcad#5502): the page never scrolls for a column
  that can be made to fit.
- **An activity feed on a card** (mitcad#2347, the MitCad Cloud card's
  Activity): a section heading (sentence case, small, DemiBold, dim) with
  the number of unread entries beside it as a small pill in the
  information badge's colors (its words, *3 unread*, in the tooltip and for
  the screen reader) and a *Show All* link at the heading's right; under it
  the newest few entries (five at most), one line each with a 16 px icon
  for the entry's kind and a sentence in words that names who and what
  (*Ben Example starred Cable clip*), never an id; unread ones in bold
  until the feed is read again; the entry's longer text in the tooltip. A
  row is a link: the whole row is clickable with the hover tint of the
  page's rows and opens the entry's own page. Entries count as read once
  shown a moment, not when the page only flashes by; the feed is read only
  while the page shows, and not at all while its service is off.
- **A service's gallery in a page's column** (mitcad#2335, the Start
  page's Community row): the row that leads to it shows only while the
  service is turned on, and nothing is fetched before the row is chosen.
  Its items are cards in the style of the column's other cards (the
  picture box, the bold title, the license on the accent's pill where the
  designs have their type, dim lines with 16 px icons); its categories
  are filter chips (All first) in rows that wrap; the column's own search
  field searches it while it is shown, after a short pause in the typing.
  An item's tags (mitcad#2386) are small pills on its card, in the look of
  the project card's tags (the hover fill, an 8 px radius, the small
  font; the accent's tint under the pointer), as many as the card's width
  and the lines left down to its picture's bottom edge hold (the cards of a
  row stay as high), in their order: a click on one narrows the gallery to
  it and does not open the item. A tag is never dropped without a word:
  the ones with no room are behind a "+N" pill in the same look after the
  last one shown (mitcad#2484), its tooltip naming them; its click opens
  the item's details, where every tag is a button. A tag chosen is a checked chip after the categories with its ×
  after the word; a click takes it away. In the item's details its tags
  are the same pills as buttons, which go back to the gallery narrowed.
  An item's details replace the cards in place, with a breadcrumb back
  and one primary button for the action the item exists for; an action
  that needs more (an account) puts Sign In… in its place with one dim
  line why, and an action the item does not allow is not shown, its
  reason in that line. A failed call is a quiet line with the warning
  icon and Retry in the column, never a dialog, in words without ids or
  addresses.
- **A service's gallery in a picker window of its own** (mitcad#2360,
  Insert from Community; a tab of Browse Components until mitcad#4070):
  a window titled as its command, never a tab of a window that lists
  other kinds of things (library components stay in Insert from
  Library). Its command is offered only while the service is turned on,
  and the window asks nothing of the service until it is shown. It has
  a picker window's layout: the filters above the results (the search
  field, a category choice with All first, and a check box for what is
  hidden by default, such as Show drafts), the results as tiles with
  their pictures, the details beside them, and one primary button, whose
  text follows what the chosen item allows (Insert, or Sign In… when an
  account is needed), disabled with its reason in a dim line under the
  details when the item allows nothing. An item that is not final (a
  draft) says so on its tile and in its details in words. A failed call
  is a quiet line under the results, in words, never a dialog.
- **Grouped navigation with per-group add rows** (mitcad#2336, the Start
  page's project groups): a page's navigation column that lists things
  by where they live has one group per place, each with a header in the
  section headings' style (sentence case, small, DemiBold, dim: *My public
  projects*), a fold arrow before it (the folded state remembered), and at
  its right only one short piece of state: the storage of the place that
  holds the quota (*1.2 of 5 GB*, the warning color and the warning icon
  near the limit, its tooltip in words), or the number of rows while
  folded. A group shows only while its place exists for the account (a
  service turned on, a paid plan, a membership); its rows have **one icon
  each** saying where the thing lives, never a second badge (the group's
  name says what the icon does not: public or private). A row nested in a
  folder takes one tree step (16 px) a level. Each group ends with its own
  add row in Title Case with an ellipsis (*Add Project…*, *New Public
  Project…*), the `add` icon in the rows' place; an opened folder has an
  add row of its own that adds into it. No global add row serves every
  group. Renaming and a new folder edit the name in place (Enter keeps,
  Escape gives up); a refusal is asked again in place, its reason in the
  error color under the name, never a dialog. Moves within a group are
  drag and drop (the target outlined in the drop color) and the menu;
  between groups only the menu. The last move or rename is undone from its
  notice at the top of the content column (its words, **Undo**, the close
  mark); a failure is that notice in the error color, in words.
- **The add card** (mitcad#2336): an add row opens a card in the content
  column, not a dialog, set up for what that group makes: its title is the
  add row's text without the ellipsis, one dim line says where it goes
  (*In MitCad Cloud, My public projects*), and only that group's fields
  follow (labels above fields, in sentence case). Several ways of adding
  are tiles side by side (an icon, a bold title, one dim line under it),
  the chosen one in the accent's outline. A field checked as it is typed
  says what it found in one line under it (✓ and the words). The first
  field has the keyboard, Enter makes it, Cancel returns the column to
  what it showed; the primary button is the verb of the way (Create,
  Clone, Open). The dialog with every option stays reachable from the card
  (More Options…). The card holds still: switching between its ways or a
  check or refusal appearing moves no row and no button. A line under a
  field for its check or refusal keeps its room while it is empty, and a
  way with fewer fields leaves the others' room empty rather than pulling
  the buttons up. A choice of where something goes names its top level
  by the group's own name, never a word such as "the top". A card that
  opens lower than the page (a publish or move form in a low window) is
  brought into sight: the page scrolls just far enough to show its title
  and its buttons, the buttons first where the card is higher than the
  page, and again when a row shown above the buttons moves them
  (mitcad#3060); a page the user scrolled stays until then.
- **The project card** (mitcad#2363, mitcad#2387): a cloud project's view
  starts with one card under its breadcrumb that manages the project: its
  name (bold) with its license and Public or Private as dim words, then a
  row per detail, each with its own pencil (the `edit` icon, a flat tool
  button at the row's end): the tags as quiet chips (the hover fill, fully
  rounded), the description as dim text. A pencil turns its row into a
  field in place, never a dialog: a one-line field keeps on Enter, a text
  field on Save or Ctrl+Enter (Enter is a new line there); Escape or
  Cancel gives up; a refusal is in the error color under the field. The
  state is one dim line (*Draft*, *Published 24 Nov 2026*) with its link
  (**View in Community**); the card's one action (**Publish…**) is at the
  name row's right and opens its fields in the card itself, labels above
  fields, Cancel and the verb (**Publish**) at the bottom right, and a dim
  line for what happens while it works (*Making the 3D view…*). A design
  card shows the design's tags as the same quiet chips after its type
  pill (as many as fit), and its menu's **Tags…** edits them in place on
  the card over that row.
