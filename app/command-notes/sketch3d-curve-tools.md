<!-- SPDX-License-Identifier: MIT -->
# Trim, Extend, Break, Split at Point and Offset in a 3D sketch (mitcad#6979)

In a 3D sketch the SKETCH tab's Modify commands `sketch.trim` (T),
`sketch.extend`, `sketch.break`, `sketch.split` and `sketch.offset` (O) start
the 3D sketch's own tools (`Sketch3dController::toolForCommand`), with the
planar commands' names, icons and keys. They send `sketch3d.trim`, `.extend`,
`.break` and `.offset`
([the reference](../../core/model-api/src/reference/sketch-3d.md#trim-extend-break-and-offset-in-a-3d-sketch)).
Code: `app/sketch/Sketch3dCutTool.cpp`; the commands' JSON, the previews read,
the crossings of a drag and Offset's chain are the plain
`app/sketch/Sketch3dCut.cpp`.

- **What the pointer picks** is the curve nearest to it on the screen, within
  10 px; an ordinary curve goes before a construction one and that before a
  linked one at the same place. The view's pick filter is the sketch's own
  points and curves. The tools place no point: the palette shows no plane,
  placement or Construction, and Tab and Up are not theirs.
- **The preview before the click** is the model's: each command with
  `preview`, which changes nothing. While a job computes the model it is asked
  for again after it. A refusal is said in red in the palette, and as the
  error of the click.
- **Trim** draws the piece that goes in the remove color, dashed, as the
  planar Trim. It acts at the release: a click trims the piece under the
  press; past 6 px the press is a drag that takes every piece its way crosses
  on the screen and the one the pointer is on, each once, and sends them as
  one `sketch3d.trim` with `pieces`. Esc while the button is held drops it.
- **Extend** has **Extend To** in the palette. **Next Curve**: a click near an
  end extends it to the next curve it meets. **Plane or Face**: the click
  picks the end; the view then picks faces, construction planes and other
  sketches, the extension to the one under the pointer is drawn, and a click
  takes it. A refused plane or face leaves the end picked for another. Esc
  drops the end.
- **Break** marks where the curve would split. **Split at Point** splits at
  the pointer's place on the curve, or at a point of the sketch under the
  pointer that lies on it.
- **Offset** takes the curves selected before it started, or the chain under a
  click (**Chain Selection**, on: every curve joined end to end, up to a
  branch; off: the curve alone). A chain in no one plane is refused at the
  pick. The pointer's place in the chain's plane gives the side (`toward`) and,
  while **Distance** is not typed, the distance, to the hundredth of the
  document's unit; a click or Enter makes the copy. **Corners** is Sharp or
  Round. A typed Distance goes as typed and stays for the next chain.
- **The tools stay on** after a click. Esc drops what is picked, then ends the
  tool; Undo first drops what is picked.
- **Logged**: `3D sketch tool Trim: started; …`, `3D sketch Trim: hover c8`,
  `3D sketch problem: …`, `3D sketch Trim: drag started at x,y`, `3D sketch
  Trim: drag crosses c3: 2 pieces`, `3D sketch Trim: drag crossed nothing`,
  `3D sketch Trim: trimmed 2 pieces: c3 left c3, c8 left nothing`, `3D sketch
  Extend: to a plane or face`, `3D sketch Extend: end of c14 picked; click the
  plane or face`, `3D sketch Extend: c14 to c5` (`plane F1`, `face … of …`),
  `3D sketch Break: c14 into c14 c31`, `3D sketch Split at Point: …`, `3D
  sketch Offset: chain c20 c22 picked`, `3D sketch Offset: refused: …`, `3D
  sketch Offset: made c35 c37 from c20 c22`, `3D sketch Esc: Offset pick
  dropped`, and the palette's `3D sketch control Extend to Plane or Face at
  x,y`, `Extend to Next Curve`, `Round Corners`, `Sharp Corners`, `Chain
  Selection` and `3D sketch field distance at x,y`.
- **Tests**: `app/tests/sketch3d_cut.cpp` (the commands, the previews, a
  drag's crossings, the chain), ui-sketch3d-curve-tools (Linux, Floating).
