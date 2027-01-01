<!-- SPDX-License-Identifier: MIT -->
# Inlay in the CNC panel (mitcad#8015)

`make.cam_inlay` (CNC › 2D Milling, after V-Carve; icon `cnc-inlay`) adds one
half of an inlay to a setup. What it cuts: [docs/cam.md](../../docs/cam.md#inlay);
the operation's fields:
[CAM: Inlay](../../core/model-api/src/reference/manufacturing.md#cam-inlay).

The panel is V-Carve's, Areas, typed text and Clearance Tools included, with
these rows of its own in the section V-Carve has for its depths, headed Inlay:

| Row | Input | Shown | Empty |
|---|---|---|---|
| Half | `inlay_half` | always | Pocket or Piece |
| Pocket Depth | `inlay_pocket_depth` | always | Needed |
| Bottom Gap | `inlay_bottom_gap` | always | 0.5 mm |
| Surface Gap | `inlay_surface_gap` | Piece | 2 mm |
| Border Width | `inlay_border_width` | Piece | 10 mm |
| Walls | `inlay_walls` | always | Sloping or Straight |
| Side Clearance | `inlay_side_clearance` | Straight | 0.1 mm |

- V-Carve's Start Depth and Flat Depth are not there: the lengths above set
  them. Flat Stepover, Sharp Corner Angle and Tolerance are the V-bit's and
  hidden with Straight.
- **Walls** changes which tools fit: V-Carve's V-bits, or flat end mills.
- **Maximum Stepdown** says *Needed* for a piece with sloping walls, and the
  panel does not finish without it; *One pass* for a pocket.
- Finish adds, keeps or deletes the V-Carve Clearances as V-Carve's does,
  with the same log lines.

Tests: `tools/ui-cam-inlay-test.sh` (both halves in both layouts),
`app/tests/cam_tool_fit.cpp`.
