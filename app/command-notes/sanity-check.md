<!-- SPDX-License-Identifier: MIT -->
# Sanity Check of a CNC setup (mitcad#8011)

**Sanity Check** on a setup's Browser row (`runCamAction("sanity_check")`) and
the note row `sanity_check` of the setup's panel, shown while a setup is
edited, call `MainWindow::checkCamSetup`
(`app/cam/MainWindowCamSanity.cpp`). What it checks: docs/cam.md "Sanity
Check".

- **The report** is the model's (`cam_sanity_check`, a `jobQuery` with
  progress and Cancel) on Simulate's Stock Detail. Its labels are translated
  with the setup sheet's (`camPageLabels()`); the model's own sentences stand
  in `<span class="said">` and are translated by `camSanityPage()`.
- **The window** (`CamSanityDialog`) is a `QTextBrowser` that draws the
  page's SVG pictures itself, at most as wide as the window, in the
  application's font and colors. It opens no link and reads nothing the page
  names. Save… writes the page with its pictures in it.
- **What a session keeps**, a setup at a time (`camReview()`), for the design
  in the window (`m_mcpDocumentId`; another design drops it): the answer's
  `reviewed`, replaced only by an answer that has one, and the file Post
  Process wrote last (`keepCamPosted()`, called after a successful write
  only). The file is read when the check runs.
- **Log lines:** `CAM sanity check: <fail|look|unchecked|pass> <check>:
  [<operation>: ]<message>` for each flag, `CAM sanity check made: setup <id>,
  <passed|did not pass>, program <kept|not kept>, saved file <state>`, and
  `cancelled`, `not made`, `written`, `not written`.
- **Tests:** `core/model-tests/cam/src/sanity_check_8011_tests.rs` (the checks
  and the comparison), `app/tests/cam_sanity_dialog.cpp` (the window),
  ui-cam-sanity-check (Linux: right-click, panel, saving, posting).
