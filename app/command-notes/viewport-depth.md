<!-- SPDX-License-Identifier: MIT -->
# The 3D view's depth put back by drawing it (mitcad#8086)

GitHub mitcad/Mitcad#2133: a Quadro K4100M with NVIDIA's driver 470.256.02 on
Linux. After an orbit dark blocks lay over an unselected, shaded body in the
upper part of the 3D view and stayed; the body dragged lower was clean.
Preferences' Anti-aliasing Off changed nothing.

**What the frames with and without samples share.** A full frame of shaded
bodies (`app/view/BodyStencil.cpp`) copies the view's depth aside, draws the
faces at their own depth, copies the depth back, draws the faces with their
offset into it, and does the same once more round the second pass's edges. Each
copy back was a `glBlitFramebuffer` into the depth that is drawn on next.

**What is inferred.** Blocks of pixels fixed to the view are the shape of a
graphics card's coarse depth. If the driver leaves that as it was before the
blit, faces drawn next are rejected in whole blocks, and what lies behind the
body shows there. Nobody has seen this happen: the tests' renderers copy
rightly, and no computer here has that driver.

**What MitCad does.** On Linux with NVIDIA's driver 470 or older the depth is
put back by drawing it: `BodyStencilFrame::drawDepth` draws a triangle over the
view whose fragments write each sample's depth from the copy, then a texture.
So is the depth of the two copies that are drawn on (the fills' marks', the
highlights'). The stencil (the bodies' numbers, the marks) is still copied.
Every other driver copies as before. `viewportDepth` in
`app/view/ViewportDepth.hpp` decides, by `GL_VERSION`;
`MITCAD_VIEWPORT_DEPTH=drawn` or `copied` decides over it.

**Log.** `Viewport depth put back by drawing it on NVIDIA's driver 470
(mitcad#8086); MITCAD_VIEWPORT_DEPTH=copied copies it`, once a session. Nothing
where it is copied by default. A reporter who still sees blocks with that line
has another cause.

**Tests.** `app/tests/viewport_depth.cpp` (the rule for the reported driver);
`tools/ui-view-depth-put-back-test.sh` (a filleted body high and low in the
view, Anti-aliasing Auto and Off: the drawn way gives the copied way's picture,
and its front face has no hole). The two pictures may differ by 200 pixels:
Mesa's llvmpipe reads and writes a 24-bit depth a step off for 5.2 of its 16.8
million values, so the drawn depth is not quite the copied one there; NVIDIA's
driver 580 gives every value back as it was (both measured with the shader of
`drawDepth`; a 32-bit floating-point depth is exact on both). The grid is off
in the test: its lines are made from where the camera was on its way.
