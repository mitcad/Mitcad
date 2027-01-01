<!-- SPDX-License-Identifier: MIT -->
# Texture in the CNC panel (GitHub #2036)

`make.cam_texture` (**Texture…**, CNC › 2D Milling, after V-Carve and Inlay;
icon `cnc-texture`) adds many short strokes of a ball end mill or a V-bit to
a setup. What it cuts: [docs/cam.md](../../docs/cam.md#texture); the
operation's fields:
[CAM: Texture](../../core/model-api/src/reference/manufacturing.md#cam-texture).

The panel is the shared one of the operations (`camOperationCommand`), as
Trace's. Its rows (its own ones in `app/cam/CamTexturePanel`):

| Row | Input | Shown | Empty |
|---|---|---|---|
| Areas, or Curves with Picked Curves | `geometry` | always | The stock's outline; Picked Curves: Pick the curves |
| Top | `top` | without Follow Surface | the stock's top |
| Step Down | `step_down` | always | calculated |
| Stepover | `stepover` | Rows | 40 % of the diameter |
| Strokes | `texture_strokes` | always | Rows or Picked Curves |
| Follow Surface | `texture_follow_surface` | always | a check box, off |
| Boundary Offset | `texture_boundary_offset` | Rows | 0 mm |
| Min Cut Depth, Max Cut Depth | `texture_min_depth`, `texture_max_depth` | always | 0.5 and 1.5 mm |
| Min Cut Length, Max Cut Length | `texture_min_length`, `texture_max_length` | always | 10 and 30 mm |
| Max Overlap (%), Variation (%) | `texture_max_overlap`, `texture_variation` | Rows | 50 and 50 |
| Angle | `texture_angle` | Rows | 0° is typed in |
| Seed | `texture_seed` | always | 1 is typed in |
| Skip Strokes in Air | `texture_skip_air` | always | a check box, off |

- **What the areas take:** level faces, sketch profiles, closed edges and
  sketch curves, a sketch text and a whole sketch. With Follow Surface faces
  of any shape, by what they cover seen from above. Along Picked Curves open
  ones too.
- **Not there:** Bottom, Direction, Stock to Leave and the way in, since the
  Cut Depths and the strokes themselves say all of it.
- **Tool:** ball end mills, engraving cutters and chamfer mills
  (`Cutters::Texturing`).
- **Seed** is a whole number from 0 to 4294967295; others are refused at the
  field.

Tests: `tools/ui-cam-texture-test.sh` (preview, cancel, edit and posting in
both layouts and a narrow window), `app/tests/cam_tool_fit.cpp`.
