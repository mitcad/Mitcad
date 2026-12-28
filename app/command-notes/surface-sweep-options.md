<!-- SPDX-License-Identifier: MIT -->
# Surface Sweep's Type, rails, taper and twist (mitcad#6975)

The **Surface Sweep** panel (`surfaceSweepCommand` in
`app/commands/SurfaceCommands.cpp`) has the solid Sweep's **Type** and what
goes with it, for profiles and for sketch curves (GitHub
mitcad/Mitcad#1956; the model's
[options of curves](../../core/model-api/src/reference/sweeps-surfaces.md#surface-sweeps-of-curves-with-a-sweeps-options)):

- **Single Path** (`single`, the default): Orientation, **Taper Angle**
  (`taper`) and **Twist Angle** (`twist`); a zero writes nothing.
- **Path + Guide Rail** (`rail`): **Guide Rail** (`rail`), an optional
  **Second Rail** (`rail2`), **Profile Scaling** (`scaling`) and **Rail
  Point** (`rail_point`). The rails take what Path takes, a surface body's
  free edges too, and write `datum_links` as Path does.
- **Path + Guide Surface** (`surface`): **Guide Surface** (`surfaces`),
  faces of bodies.

Editing (`canEdit`): a sweep with an extent, an end scale, a fixed binormal
or Flip, with a rail or guide faces beside a taper or a twist (which the
model then ignores), or with a chained path or rail holds something that the
panel does not show, so it opens in no panel. A frame made through the API
is kept while the sweep stays a perpendicular Single Path.

Test: `tools/ui-surface-sweep-options-test.sh`.
