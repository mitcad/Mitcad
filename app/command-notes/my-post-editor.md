# Save as My Post: every setting, cycle and operation lines, post files

GitHub mitcad/Mitcad#1977; docs/cam.md, "Posts of your own".

- **Where:** the dialog *Save as My Post* (`camMyPostDialog`) from Post
  Process or Edit Machine's Controller. These rows are a milling post's;
  *File extension* is a turning post's too.
- **Start from** (`camMyPostStartFrom`; a new post, not one of your own
  opened again): the chosen controller's post or **Generic G-code**
  (`cam_my_post_template` with `generic`). Choosing the other fills the
  dialog in again.
- **File extension** (`camMyPostExtension`), **Comment style**
  (`camMyPostCommentStyle`: `( )` or `;`), **Arcs** (`camMyPostArcs`: G2 and
  G3, or Short lines), **Full circles** (`camMyPostFullCircles`: One arc, or
  Two half circles; unavailable without arcs) and **Drilling cycles**
  (`camMyPostDrillingCycles`: None, Modal, Per hole).
- **Drill (G81)**, **Drill with dwell (G82)**, **Peck drill (G83)**, **Chip
  breaking (G73)**, **Ream (G85)** and **Bore with dwell (G89)**
  (`camMyPostDrill`, `camMyPostDrillDwell`, `camMyPostDrillPeck`,
  `camMyPostDrillChipBreak`, `camMyPostReam`, `camMyPostBore`): the cycles'
  lines, unavailable with Drilling cycles None. Empty: written as moves.
- **Tap (G84)**, **Left-hand tap (G74)**, **Rigid tap (G84)** and **Rigid
  left-hand tap (G74)** (`camMyPostTapRight`, `camMyPostTapLeft`,
  `camMyPostRigidTapRight`, `camMyPostRigidTapLeft`): empty refuses such a
  tap. **Rigid tapping by G33.1** (`camMyPostRigidTapG33`) is LinuxCNC's, in
  place of the rigid lines, which it makes unavailable and does not save.
- **Operation start** and **Operation end** (`camMyPostOperationStart`,
  `camMyPostOperationEnd`).
- The rest of the post's data: **Keep ?, ~ and ! out of comments and names**
  (`camMyPostRealtime`), **Start** (`camMyPostStart`), **First manual tool**
  (`camMyPostManualFirst`), **Pause** (`camMyPostPause`), **Length offset
  after every tool change** (`camMyPostToolLengthOffset`), **Park**
  (`camMyPostPark`), **Feed decimals in mm** and **in inches**
  (`camMyPostFeedDecimalsMm`, `camMyPostFeedDecimalsInch`).
- **Import Post…** (`camPostImportPost`, `camMachineImportPost`): a post
  file (`cam_my_post_read`), kept in the design and in your library and
  chosen as the controller; logged `CAM my post imported: my:shared, version
  1`. Refused: "Could not import *file*:" with the model's words, logged `CAM
  my post not imported: …`, nothing kept.
- **Export Post…** (`camPostExportPost`, `camMachineExportPost`): the chosen
  post of your own to a file (`cam_my_post_export`), logged `CAM my post
  exported: my:shared to …`. With a built-in controller chosen it says to
  save its post as My Post first.
- **Test:** `tools/ui-cam-post-editor-test.sh` (Floating) and its `-docked`
  one; the model's in `core/cam/src/my_post/tests.rs` and
  `core/model-tests/cam/src/my_post_2838_tests.rs`.
