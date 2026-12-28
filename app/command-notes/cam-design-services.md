<!-- SPDX-License-Identifier: MIT -->
# Setups and operations in Version History, Dependencies and comments (mitcad#7223)

- **Version History**: the comparison has a section `CNC:` (the diff's `cam`,
  [reference/documents.md](../../core/model-api/src/reference/documents.md)): a line for each setup in which
  something differs, its operations' and toolpath patterns' lines under it,
  then the machines, nests, posts and holders. The fields are named as the
  panels name them, in the interface language (`withCamLabels`,
  `files/VersionComparison`). The names of the setups, operations and patterns
  that are not deleted are links: a click on such a line, or Enter with the
  caret on it, selects the row in the Browser of the open design
  (`BrowserController::revealCam`); one that is not in the open design says so
  in a tooltip. Logged: `Version History selects Pocket 1: in the Browser` (or
  `not in the open design`), after the Browser's own `Revealed Pocket 1`.
- **Dependencies…** (`browser/DependencyRows`,
  [Dependencies of a design object](../COMMANDS.md#dependencies-of-a-design-object-mitcad5752)) is also in the menu of a setup and of an operation, and its
  rows name them: "Pocket 1 in Setup 1", a nest by its name, why as **Input**,
  **Stock**, **Fixture**, **Work zero**, **Setup**, **Operation** (the
  operation it goes by) or **Nest**. Every row has its object's icon: a
  feature's as in the Timeline, a setup's and an operation's as in the Browser.
  A click on a setup's or an operation's row selects it in the Browser; Find in
  Browser and Edit take them too. A nest, which has no row there, takes
  neither.
- **Deleting** what setups or operations use asks first, also when no feature
  goes with it: the question lists them (the `dependents` query's `cam`) apart
  from the features that are deleted too, for they stay. Not those the same
  deletion takes away. Logged "Delete Sketch2: used by Pocket 1 in Setup 1?".
- **Add Comment…** (*Comments*, [COMMANDS-3.md](../COMMANDS-3.md)) is also in the menu of a
  setup, an operation and a toolpath pattern, after Delete
  (`{"cam_setup": id}`, `{"cam_operation": id}`, `{"cam_pattern": id of one of
  its operations}`). Such a comment has no pin: its row in the Browser has the
  comment's mark, the `comment` icon after the name, while the comment is not
  resolved, its tooltip the pin's and kept from agents as it
  (`BrowserPanel::setCommentMarks`; logged
  "Browser comment marks: Root/CAM/Setup 1/Pocket 1" or "none"). A click on
  the comment's row in the Comments panel selects the row in the Browser
  ("Comment target shown: C1: Pocket 1 (in the Browser)").
- **UI tests**: `tools/ui-cam-design-services-test.sh`,
  `app.ui-windows-cam-design-services` and `app.ui-macos-cam-design-services`
  run `tools/ui-scripts/cam-design-services.mitcad-ui`: a feed changed and its
  versions compared, Dependencies… from the sketch to the operation, a comment
  on the operation. The unit tests: `cam_rows`, `version_comparison_cam`,
  `dependencies_cam`.
