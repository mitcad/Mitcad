<!-- SPDX-License-Identifier: MIT -->
# Browser: a placed part whose source has failed features (mitcad#7658)

A placed library part or linked design whose source has features that failed
while others of its bodies are here is marked on every row of its
occurrences, as its feature is in the timeline. The model decides what
failed ([the API
reference](../../core/model-api/src/reference/linked-designs.md#failed-features-of-a-placed-parts-source));
the Browser shows the `components` query's `source_failures`
(`DocumentSnapshot::Component::sourceFailures`,
`BrowserPanel::markSourceFailures`):

- The row's icon has the warning badge and its name the warning's color. An
  error on the row (options that cannot be made) and holes out of date come
  first.
- The tooltip lists the first five failed features with their reasons, then
  *and 3 more, listed in the warning of its feature in the timeline*.
- A warning acknowledged on the feature (Acknowledge Warning) leaves the row
  unmarked; its tooltip still says what failed. There is no mark while the
  feature is suppressed or after the marker.
- Insert, Edit Options and Update Link show each failure as a warning in the
  message area too (`Link line (<command>): <line>` in the log).

Log line: `Browser level Root/Star knob D25 M5:1: warning` (`acknowledged`,
`none`), written when a row's level changes. Tested by the app.unit test
`browser_source_failures`.
