<!-- SPDX-License-Identifier: MIT -->
# Ground shadows and Ambient occlusion in the shaded view (mitcad#8209)

GitHub mitcad/Mitcad#2170: shadows on the ground and darker recesses help to
read a model, and there was neither without the renderer.

**The settings.** Two check boxes in Preferences › 3D View › Light sources,
under the lights: **Ground shadows** (`light_ground_shadows`,
`view/lights/groundShadows`) and **Ambient occlusion**
(`light_ambient_occlusion`, `view/lights/ambientOcclusion`), both off by
default. They are fields of `ViewLighting`, so the view shows a change at once,
Cancel, Apply, Restore Defaults, Export and Import Settings and the other
windows follow as for the lights, and `ViewLighting::describe` ends with
`, ground shadows on` and `, ambient occlusion on` while they are.

**Where they are drawn.** In the shaded styles (`shadedFaces`), not over a
rendered image, nor in a CAM setup's picture, a study's report and a library
part's preview (`OcctViewer::WithoutShadingEffects`). A snapshot shows what the
view shows. Code: `app/view/ShadingEffects.*`, `OcctViewer::updateShadingEffects`.

**Ground shadows.** The bodies shown, those beside the picture and see-through
ones too, are drawn from below, straight up, into a depth buffer of 256 x 256
pixels. Its lowest value is the ground; what it covers, blurred on the processor
once narrow and once wide (the less the higher the body stands), is the shadow's
texture. It is made again when `OcctViewer::sceneChanged` ran or a body's place,
box or visibility differs from the frame before, not when the camera moves. An
object without picks and bounds (`GroundShadowObject`) draws it in the layout
grid's layer: over the grid, under everything else, in the lighter frames of a
motion too. Not while the camera looks at the ground from below or along it.
The light comes from above and does not follow the Main light, which turns with
the camera.

**Ambient occlusion.** Right after the bodies' faces are drawn at their own
depth (`BodyStencilFrame::drawLayerFaces`), before their edges: 24 places round
each pixel are read from that depth, up to 8 % of the diagonal of the bodies'
box away and at most 12 % of the view's height; a place over the face's plane
takes light from it. Smoothed over 4 x 4 pixels, the result multiplies the
colors where the stencil has a body's number. Edges, sketches, highlights and
the background keep their colors. See-through faces have no depth and are
neither darkened nor darken others. It rests in the lighter frames of a motion
(`MotionRelief`) and in Anaglyph 3D.

**Drivers.** Both need OpenGL 3.3; without it the view is drawn as with both
off, and the log says so.

**Log.** `View ground shadow: under the bodies at 0.0 mm`, `none, no body
shown`, `none, the ground is not seen from above`; `View ambient occlusion:
drawn` or `not drawn, …` with the reason. Each when it changes.

**Tests.** `tools/ui-ground-shadows-test.sh` (each alone, both, neither, by the
view's pixels; Cancel, saved settings, Restore Defaults; from below, moved,
hidden) and the settings in the unit test `view_lighting`.
