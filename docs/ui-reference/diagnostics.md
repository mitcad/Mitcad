# User text, places and diagnostic detail

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**What a text says** (mitcad#1327, mitcad#1741; called "What a message
says" before it covered every text): the rules below hold for messages and
for every other text a person sees.

- A warning reports a fault in the result, never the internal method that
  built it. A fillet built as rings, with the faces' cut-outs cleared, or
  with the kernel's own tangent chains has no warning for that; it warns
  only where its result is faulty (an edge or a sliver left on a face it
  runs onto, a corner that folds back on itself), and a deviation no one
  can see (a three-fillet corner's 0.057 mm on a radius of 3) is no fault.
- A message says what is wrong in the design's terms, never with
  topological names (`E{…}`, `F4:side(…)`, `V{…}`) or sketch region keys
  (`r{…}`, mitcad#1334), which the user sees nowhere: "The fillet hangs
  0.06 mm past the edge of the face beside it.
  Check the result.", not "the fillet of edge E{…} reaches … past the edge
  of face F4:side(…)".
- The places a notice is about (faces, edges and vertices of a body, a
  region of a sketch, a point, a small box, an occurrence with every body
  it places, a joint as the pointer over its Browser row draws it) are its
  `places`, which keep
  the names for agents
  and logs. Where a notice is shown, the pointer over it paints its places
  in the view as the selection preview draws them, seen through what
  hides them and never picked, and moving away clears them: the command
  panel's message (the preview's made faces too), a Timeline item with
  its tooltip, a feature's Browser row, the Floating message band and the
  Docked status line, in both chromes. A place out of sight is painted
  all the same; the view does not move. The AppKit frontend does the same
  over its command form's message, Timeline item and Browser row
  (mitcad#1333). A result row of a command panel paints its own places the
  same way (Measure's distance, a position's point), and a result group
  that stands for several items paints them all while the pointer is over
  its header (mitcad#3702: Measure's *Chain (3 curves)*).
- The model takes the names out of a message built with them and puts
  them into its places, naming their kind in the text ("the fillet of an
  edge"); new messages are written without them from the start.

**Diagnostic data** (mitcad#1612). Keep these out of visible text.

- topological names: `E{…}`, `V{…}`, `F3:side(…)`, and bare ones such as
  `F1:top`, `F35:end` or `F1:side0`;
- sketch region keys: `r{…}`;
- internal ids: a sketch's `k5`, `p15`, `c14`, `r2`, `t3`, a feature's
  `F57`, a body's `F2.b0`;
- diagnostic coordinates such as `(28.28, -28.28, 202)`.

That holds for every place a person reads it, not only messages
(mitcad#1741): the status bar and the Floating message band, notices, the
selection card (the idle card: a selected profile is "Profile of
Sketch3" with its area and perimeter, never its region key), the command
panel's rows and lists, labels and cards, Timeline and Browser rows and
their tooltips, every tooltip, menus, dialogs and window titles, sketch
refusals, and export and import errors ("a face could not be triangulated
(its surface: plane)", not "… F1:side0 (cylinder)"). An item is named by
its kind and its owner's name (`pickListText`,
`CommandContext::itemText`, `sketchItemCard`), never by
`SelectionItem::logDescription()`, which is for logs, keys and agents. The message says what is wrong in words: "the chamfer
reaches exactly to the far edge of the face beside it, so that face would
end in a point; make the chamfer a little smaller or larger". The place is
painted while the pointer is over it, through the error's places (faces,
edges, vertices, points).

- **A failure is structured.** The model's `FeatureError` (in
  `core/model-base/src/notice.rs`) holds the `message` a person reads,
  its `places`, and the `detail` for agents and the log: the same
  sentence with its names, ids and points. The geometry kernel throws
  the same with `placed_error`
  (`geometry/include/mitcad/geometry/user_error.hpp`). As text it travels
  as the message and a last line `[placed: {…}]`. The application shows
  only the text before that line (`userText`, `app/framework/Json.hpp`)
  or a notice's `message`, never a model `error` string as it is.
- **The raw `error` is the agents'.** A command's `error`,
  `failed_features[].error`, the `timeline` and `feature` queries and the
  log keep the full detail with names, ids and coordinates, plus
  `places`. MCP results lead with the short cause in `error` and keep
  the full text in `error_detail` beside it (mitcad#1897, the command
  reference's "Errors"). Nothing that tells an agent which edge is lost:
  it moves to the detail and the places.
- **"A message that says where" means places that say where.** A ticket
  (also an older one, as mitcad#1185-#1260) that asks for an error that
  names the edge or the point is done with places and an MCP detail,
  never with names or a point in the message.
- **The guard.** `notice::user_text_leaks` finds what may not be shown;
  in the model's tests `Notice::new` and `FeatureError::new` assert that
  none is left (the `strict-user-text` feature), and
  `core/model-tests/api/src/user_text_guard_tests.rs` runs failing cases
  (a chamfer or fillet too large, a thread, sketch conflicts, an export)
  and checks every shown message. A scan test over `geometry/src/*.cpp`
  refuses thrown text that names an edge or a face, or prints a point,
  outside `placed_error`; one over the 3D sketches' sources refuses a
  message that names an id or a source outside `notice::said` and its
  kin, and `sketch3d_user_text_tests.rs` checks their refusals as written
  (mitcad#1644). Old texts and imported ones are still cleaned on
  the way (bare names and body uids become words, a coordinate tuple a
  point place), but new messages are written plain from the start.
- **The guard over the UI** (mitcad#1741). Every Linux UI test reads all
  the text the application shows after each step
  (`app/framework/VisibleTextGuard.cpp`, with `MITCAD_TEST_TEXT_GUARD`
  set by `tools/ui-test-lib.sh`): labels and rich text of panels and
  cards, buttons, tabs, read-only fields and text views, the status bar
  and the message band, every shown widget's tooltip and shown tooltips,
  the rows of item views in sight (the Browser) with their tooltips,
  shown menus, window titles and the Timeline's cells. A topological
  name (`E{`, `V{`, `F3:side`, `F1:top`), a region key (`r{`) or a bare
  internal id as a whole word (`F57`, `F2` of `F2.b0`, `O3`, `k12`,
  `p15`, `c4`; not a function key, `Ctrl+F6`, `(F6)`, `F2` alone,
  `double-click or F2`, `F2 renames it`) fails
  the test with the widget's object path and the text ("Identifier in
  visible text: …"). Fields a person types in are theirs and not read.
  `tools/ui-visible-text-allow.txt` allows a token only where it is a
  test's own typed data, each entry with its reason; a text the
  application makes up is fixed instead. `repo.ui-strings` refuses
  `logDescription()` inside a `tr()` text's `.arg()` chain or a text
  setter's arguments.
