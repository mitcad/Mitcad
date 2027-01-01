<!-- SPDX-License-Identifier: MIT -->
# Ends on the runs of one curve (mitcad#8128)

GitHub mitcad/Mitcad#2153: an Intersection Curve in several runs apart gave
Blend Curve only the start of its first run and the end of its last.

- **Blend Curve** (`solid.blend_curve`): *Curve 1* and *Curve 2* each take
  either end of any open run of a curve feature's curve, the one nearer the
  pointer on the run under it. The hover's ring, the *End 1* and *End 2*
  markers, the preview, the saved feature and its edit have the same end:
  `blendEndOf` asks `sketch_curve_ends` with the clicked place (`at`) and
  keeps the `run` it answers with the pick
  ([One run of a curve in several, as an
  end](../../core/model-api/src/reference/sketch-3d.md#one-run-of-a-curve-in-several-as-an-end)).
  An edit shows and keeps the stored run; one that is lost has no marker,
  and the model says so until the end is picked again.
- **Curve on Face** (`surface.curve_on_face`): *Start Target* and *End
  Target* clicked, and the first or last point dropped on a curve's end,
  take the same end of the same run (state `start_target_end`,
  `end_target_end`); the panel's Undo gives the one before back.
- **A closed run clicked**: "That part of the curve is closed and has no
  end to join: pick an open part."
- **Clicked again**: a click on the curve picked already, at another of
  its ends on these runs, moves the pick there instead of taking it out
  (`InputDef::repickChooses`), as the hover's ring shows.
- **Unchanged:** a curve in one run, a sketch curve and an edge; a curve
  feature picked in the Browser or the timeline, where no place is clicked
  (the whole curve's end); Keep Point; both layouts.
- **Tests:** ui-blend-curve-runs (Linux, `tools/ui-blend-curve-runs-test.sh`,
  `tools/ui-scripts/blend-curve-runs.mitcad-ui`), `curve_runs_8128_tests` and
  `cli.blend_curve_runs_8128`.
