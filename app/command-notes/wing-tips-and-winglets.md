<!-- SPDX-License-Identifier: MIT -->
# Guided wingtips, winglets and transitions in the Wing panel (mitcad#7785)

Rows of `solid.wing` beside those of
[Wing](../COMMANDS.md#wing-mitcad6185), all in `commands/WingSections.cpp`. The
shapes and the defaults are [docs/wings.md](../../docs/wings.md)'s, the fields
[the API reference](../../core/model-api/src/reference/solid-features.md#wingtips)'s.

**Winglet** in **Shape** under Wingtip shows Height, Cant Angle, Winglet Sweep,
Toe Angle, Winglet Tip Chord, Winglet Twist and Junction Radius. Their inputs
are `wingtip_winglet_<field>`, not the `wingtip_<field>` of the other shapes
(`TipValue::row`): the Height of an Elliptical tip moves its point and is no
winglet's length, so nothing goes over when the shape changes. An empty row
shows in gray what the wing takes: the last chord, 90°, 30°, 0°, half the last
chord, 0° and 15 % of the last chord.

**Guided** shows two pick rows, Leading Guide (`wingtip_leading_guide`) and
Trailing Guide (`wingtip_trailing_guide`; `wingGuides()` has both with their
fields). They take curves of a sketch or a 3D sketch, edges and curve features.

- The path itself is an object beside the picks, `<input>_path`. A change of
  the picks makes it with `WingHooks::path` (the command's `pathOf`, without
  Chain Selection: two guides of one sketch may meet), or keeps the reason as
  its `error`. So `addWingShape` needs no design to make the definition, and
  the unit test none either.
- A stored path is kept as it is until the picks change, one with `chain` too.
  A path that is no pick keeps the wing out of the panel (`canEdit`).
- While a guide is missing the panel says which edge's curve to pick
  (`Built::asking`), the leading one first. What the curves themselves are
  refused for (they cross, start elsewhere, end at different distances) comes
  from the model with the preview.

**End Profile** (`wingtip_end_shape`) of both shapes is Same as Last Station,
Same as Root, Own Profile (the airfoil's rows, `wingtip_end_`) or Sketch
Profile, picked in `wingtip_sketch_profile`. Beside a guided tip an airfoil's
lengths are not told: its chord is known from the curves only.

**To Next Section** (`transition`) is a row of the selected section: Break,
Tangent or Smooth. The last section and a wing of one panel have none to show; a
stored one stays in the definition, for the panel that may come after it. Break
is not written.

**The note** under the panel has two more lines with a winglet, Wingspan along
the wing and Winglet's rise, from `wing_info`.

The values have no handles in the view.

**Tests**: `app.unit` (`wing_tip_shapes.cpp`: which rows are shown, the
defaults, the picks and what is asked for, stored ones opened and built again),
`core.model.features-construction` (`wing_7785_tips_tests`), `core.wing`
(`guided`, `winglets`, `transitions`), `geometry.wing_custom_tips` (the bodies).
