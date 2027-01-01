# Lines wider than a pixel in a core profile: 1840

mitcad#2063 (GitHub mitcad/Mitcad#440): on macOS, Preferences › Display ›
Selected line width changed nothing; selected edges, the hover and sketch
curves stayed as thin as before.
Back to the [port's README](../README.md).

## Overview

- **1840** draws lines wider than 1 pixel in an OpenGL core profile: the
  standard line programs get a geometry stage that draws each segment as
  a screen-space quad of the line's width, keeping the line's depth, its
  stipple pattern and its colours. Compatibility profiles, OpenGL ES and
  lines of width 1 are drawn as before. It also adds two tests that an
  application turns on: of [lines](#lines-tested-against-the-faces-depth-at-their-centre-mitcad5450)
  and of [points' markers](#points-markers-tested-against-the-faces-depth-at-their-centre-mitcad7897)
  against a copy of the faces' depth, at their centre.

## The case

MitCad's view on macOS is an OpenGL 4.1 core profile (macOS offers a
legacy 2.1 context or forward-compatible core ones, and OCCT needs
shaders); on Linux and Windows it is a 4.5 compatibility profile.
`OpenGl_Context::SetLineWidth` calls `glLineWidth` only on OpenGL ES or
when `core11ffp` is set, and `core11ffp` is null in a core profile (a
forward-compatible core context does not draw wide lines through
`glLineWidth` in any case). So on macOS every line OCCT draws was 1
device pixel wide, half a point at device pixel ratio 2: the highlight
widths of mitcad#1803, the sketch curves, their halo and a feature's
input lines alike.

Drawing the wide lines in MitCad's Qt overlay instead was ruled out: the
overlay has no depth test against the bodies, would lose the faint dashed
copies of the sketches and of the selection behind the bodies (mitcad#1762,
mitcad#1956) and cannot reach OCCT's own hover and selection styles.

## 1840: wide lines as quads

### 1840-tkopengl-lines-wider-than-a-pixel-in-a-core-profile-drawn-as-quads

- `Graphic3d_ShaderFlags_WideLine` (0x4000; `Graphic3d_ShaderFlags_NB` is
  now 0x8000, and `Graphic3d_ShaderFlags_NeedsGeomShader` includes it): a
  program that draws lines as quads.
- `Graphic3d_ShaderManager` gives such a program a geometry stage that
  takes a line segment (`layout (lines) in`, a triangle strip of 4
  vertices out; `Graphic3d_ShaderObject::CreateFromSource` with 2 input
  vertices). It clips the segment by the near plane and draws a quad
  `occLineWidth` pixels wide around it in window coordinates, extended by
  half the width at each end so that the segments of a polyline join
  without gaps, counter-clockwise. The quad's w is the segment's, and its
  depth is the line's at every pixel, whatever its width: the window depth
  of its ends goes on along the segment by the half width (window depth is
  affine in window coordinates along a segment, in a perspective
  projection too; mitcad#3035). Each corner passes on the vertex outputs of
  its end of the segment; the fragment stage is the line program's own:
  the colour, the stipple pattern (from `gl_FragCoord` along the line's
  major axis, so a dashed or dash-dot line stays so), the clipping planes.
  The lit line programs take the same stage.
- `OpenGl_ShaderManager::ToExpandWideLines(width)`: desktop OpenGL without
  the fixed-function pipeline (`core11ffp` null, `ffpEnable` off) and with
  a geometry stage, and the width times `LineWidthScale` above 1 pixel.
  `BindLineProgram` takes the line width (1 by default) and sets the flag
  then; custom programs are unchanged.
- `OpenGl_Context::SetLineWidth` sets `occLineWidth` (the width times the
  line width scale) on the active program where it does not call
  `glLineWidth`.
- `OpenGl_PrimitiveArray::Render` passes the aspect's line width to
  `BindLineProgram` for `GL_LINES` and `GL_LINE_STRIP`. While a wide line
  program draws, polygon offset is off (a line aspect's default
  `Aspect_POM_Fill` would push the quads back as it pushes the faces,
  level with the faces the lines lie on), face culling is off and the
  polygon mode is filled; they are restored after.
- Not changed: the edges of faces drawn with the polygon mode `GL_LINE`
  (`drawEdges`: dashed mesh edges, no geometry stage, or
  `usePolygonMode`) stay 1 pixel wide in a core profile; the mesh edges'
  own geometry stage already draws solid ones at their width.

MitCad's side (the same ticket): the sketch curves (2 logical pixels),
their halo, their copies through the bodies and a feature's input lines
are now their logical widths times the device pixel ratio, as the
highlights already were (`OcctViewer::lineRatio`), so that a sketch curve
is 2 logical pixels on every display.

## The quad's depth along the segment (mitcad#3035)

GitHub mitcad/Mitcad#1043: on macOS, the edges of fully constrained
sketch curves looked dashed along parts of them, in sketch mode and in the
3D view alike, while unconstrained ones looked solid. The quads first kept
the depth of the segment's ends at their corners, which lie half the width
beyond those ends: a quad's depth along the segment then depended on its
width. A fully constrained curve on a dark background (or a dark face) is
drawn over its halo, a line 3 logical pixels wider at the same depth, and
passes the less-or-equal depth test only where it is not behind it; with
the stretched depths the narrower curve lay behind its halo along half of
each segment (in a view square to the sketch the sign of a rounding
difference chose which half). There the halo showed, with the faint dashed
copy of the curve through the bodies over it: a dashed curve. The same held
against a profile's outline (2 pixels, under a curve of 2 logical pixels
times the device pixel ratio). The quad's ends now take the line's own
depth there, so lines of any width over one segment are at one depth.

## Reports and tests

- `app.ui-macos-selection-look` (`tools/ui-macos-selection-look-test.sh`,
  the shared `tools/ui-scripts/selection-look.mitcad-ui` and its
  `view-line-width` steps) reads the macOS view's pixels back: the
  selected top edge of a block at least 3 logical pixels wide at Normal
  and wider at Thick, the plain sketch line at least 2 (less the driver's
  half pixel). It keeps the view's frame after each measurement. Without
  the patch every one of them is 1 device pixel wide. The same steps run
  in `app.ui-windows-selection-look` (ratio 1 and 1.25), whose compatibility
  profiles drew the widths before.
- No test with OCCT alone in `geometry/tests/`: the defect exists only in
  a core-profile context, which those tests do not create. The patch was
  checked with OCCT alone in a core profile on Linux (an
  `OpenGl_GraphicDriver` with `contextCompatible` off, Mesa llvmpipe,
  OpenGL 4.5 core, a virtual X display, the view dumped and measured
  across each line): widths 4 and 6 drawn 4 and 6 pixels wide, 1 pixel
  without the patch; width 1 unchanged; a dashed line of width 4 dashed; a
  line on a shaded face at the face's depth drawn over it and one under
  the face hidden; in a compatibility profile the same as before.
- `app.ui-macos-sketch-solid-edges` (`tools/ui-macos-sketch-solid-edges-test.sh`,
  the shared `tools/ui-scripts/sketch-solid-edges.mitcad-ui` and its
  `expect-view-line-solid` steps, mitcad#3035): two fully constrained
  rectangles, one centred on the other's upper edge, on a dark background;
  every edge read from the view's pixels in the curves' colour all along
  (not the halo's) in the 3D view, while the sketch is edited and after
  Finish Sketch. A lone pixel where the curve and its halo, drawn at one
  depth, round apart passes (a run of at most one logical pixel, at most
  2 % of the edge; seen once in sketch mode on Linux's software renderer);
  the defect lost the curve along half of each segment. The same steps run in `tools/ui-sketch-solid-edges-test.sh`
  on Linux, whose compatibility profile the patch does not change.

## Lines tested against the faces' depth at their centre (mitcad#5450)

MitCad draws a body's edges where another body's face is the nearest in a
second pass, against the faces' depth with only the smallest depth offset
(mitcad#5232, `app/view/BodyStencil.hpp`), so that a stiffener's edges
behind a thin plate stay hidden zoomed far out. An edge lying on another
body's face (a stiffener standing on a plate) was then drawn only over its
own side: the depth test compares each fragment of a line with the face
at the fragment, while a line has its centre's depth across its width,
and the face comes nearer across that width by up to half a pixel's slope
on one side. With multisampling the edge was thinner and fainter there,
without it a pixel of a line one pixel wide whose centre fell on that side
was dropped. A fixed tolerance cannot show that half without showing
edges behind the plate too: at 10 mm per pixel half the slope of a plate
turned 55 degrees to the view is about 7 mm, and the stiffener's edges 5
mm behind the plate lie 6.9 mm behind its front face along the line of
sight.

- `Graphic3d_ShaderFlags_LineFacesDepth` (0x8000; `Graphic3d_ShaderFlags_NB`
  is now 0x10000, and `Graphic3d_ShaderFlags_NeedsGeomShader` includes
  it): a line program whose geometry stage passes on the segment's ends in
  window coordinates, as the wide line program's does, as the quad with
  `Graphic3d_ShaderFlags_WideLine` and as the segment itself
  (`layout (line_strip, max_vertices = 2) out`) without it, so that the
  rasterizer draws the line as before. A geometry stage with 2 input
  vertices now declares its output layout itself.
- Its fragment stage (GLSL 4.00) runs for each sample (it reads
  `gl_SamplePosition`): it takes the line's depth at the projection of the
  sample's position on the segment and discards the sample where that lies
  behind the faces' depth at the same point by more than the rounding of
  the depths compared: 1.5 `occLineFacesDepthStep` (the depth buffer's
  step) and 0.5 more for each pixel the faces' depth is carried. The
  faces' depth is a copy of the depth buffer
  (`sampler2D occLineFacesDepth`, or `sampler2DMS occLineFacesDepthMS` at
  the same sample when `occLineFacesSamples` is above 0) holding it at the
  sample's own position; it is carried to the line's centre along the
  face's slope, measured on each axis over the next two pixels away from
  the line where the depth changes evenly there (a plane, within three
  steps), as half the change over both. Where it does
  not (a face's edge within two pixels), that axis adds nothing and the
  sample meets the face as the depth test would.
- `OpenGl_ShaderManager::CanTestLineFacesDepth()` (desktop OpenGL 4.0 with a
  geometry stage, without the fixed-function pipeline),
  `SetLineFacesDepth(samples, depth step)` (samples -1 stops the test) and
  `ToTestLineFacesDepth()`: while it is set, `BindLineProgram` adds the
  flag and sets the two uniforms. `LineFacesDepthTexUnit(multisample)` is
  the unit the caller binds the copy to, one of Depth Peeling's lookup
  units (`OpenGl_ShaderProgram` sets the new samplers to them at link;
  Depth Peeling binds its own textures there in its passes). Nothing
  changes until an application sets it.

MitCad's second pass (`BodyStencilFrame::finish`) draws the faces into the
depth with no slope offset (`kCentreFactor`; without the test they come
0.3 of a pixel's slope nearer, which would hide the edges lying on them
here), copies that depth into a texture of the same format and
samples, puts back the depth it copied aside before the faces, and draws
the edges with the stencil test, the depth test against that depth and
the test at their centre (given the depth buffer's step). Where OpenGL 4.0
or the texture is not there, or OCCT cannot make the line program with
the test (checked once by binding it), the edges meet the faces' depth as
before.

The rounding allowed is a few steps of the depth buffer, not more: in
perspective OCCT's z fit (`Graphic3d_Camera::ZFitAll`) may put the near
plane as close as 0.06 percent of the distance to the model's centre,
where a step is about 0.1 mm per metre of distance. The first version
allowed 8 steps; seen in perspective from 9.7 m at 10 mm per pixel, the
stiffener's edges 5 mm behind the plate of `ui-edges-behind-plate` (8.7
mm along the line of sight, 9 steps, 8 behind the faces' depth with its
smallest offset) then showed in one sample of four (mitcad#5450's first
bundle check). The slope is now taken over two pixels (half the rounding
of one) and the allowance grows with the distance it is carried, so that
a line on a face keeps a step of room and a line behind it by four or
more steps is hidden.

Test: `tools/ui-edges-on-plate-test.sh` (Linux, with four samples and
without; `tools/ui-scripts/edges-on-plate.mitcad-ui` on
`edges-on-plate.json`, the plate of `ui-edges-behind-plate` with its
stiffener standing on the side in sight): in the isometric view the pixels
beside the stiffener's foot edge on the plate's side, 0.15 to 0.35 of a
pixel from its centre, are on average at least 0.35 of the way from the
plate's colour to the Edge colour (`expect-view-line-beside`), at 1 and
at 10 mm per device pixel. A line drawn over its own side only leaves
them about 0 without multisampling and about 0.1 to 0.25 with four
samples. `tools/ui-edges-behind-plate-test.sh` keeps its check: no
edge behind the plate shows through it. The patch's own drawing of wide
lines in a core profile was checked with OCCT alone in the OCCT lab
(a line of width 4 in a core profile 4 pixels wide, in a compatibility
profile too).

## Points' markers tested against the faces' depth at their centre (mitcad#7897)

A sketch's lines were hidden by the bodies' own depth since mitcad#7107; the
markers of its points still met the depth that is pushed back for the
bodies' edges. A marker is a point sprite with one depth across its whole
size. Over a 5 mm plate seen along (-0.457, 0.785, -0.419) at 10 mm per
pixel, whose depth is pushed back 21.7 mm, half of the marker of a point
11.9 mm behind it along the line of sight showed. And of a marker lying on a
slanting face the part was cut off over which the face comes nearer than the
marker's centre.

- `Graphic3d_ShaderFlags_LineFacesDepth` on a point program: no geometry
  stage, and the test at the end of the vertex stage
  (`pointFacesVertSrc`), so once for each marker, which is drawn whole or
  not at all. The faces' depth at the centre's pixel is carried from each of
  the pixel's samples to the centre along the face's slope, as for a line,
  but the slope is taken on the other side where it is not even on the first
  one (a marker at a corner of its face), and where it is even on neither (a
  face narrower than three pixels) the deepest of the four pixels around the
  centre stands for it. The deepest of the samples counts. The allowance is a
  line's: 1.5 `occLineFacesDepthStep`, and 0.5 for each pixel carried.
- A marker in sight is brought 1.5 steps in front of the nearest face under
  it, where that is nearer than its centre (every second pixel of its square
  is read). It so covers the edge of a face beside it. A larger marker drawn
  later at the same place (a selected point's ball) is never behind the
  smaller one.
- `OpenGl_ShaderManager::SetLineFacesDepth(samples, depth step, points)`:
  points only when asked. `BindMarkerProgram` passes the places of the
  framebuffer's samples (`glGetMultisamplefv`, up to 16), as a vertex stage
  has no `gl_SamplePosition`.
- Its fourth argument, the reach, is how far behind the faces a line or a
  marker may lie besides the steps (W-352): `x + z * (y - depth)^2` in window
  depth at the line's or the marker's own depth, by which a length along the
  view is the same at every distance in perspective. MitCad gave its 1.5 mm as
  steps before, taken at the nearest point of the sketch's box. Of a sketch that
  reached behind the eye every point showed through every body.

MitCad turns it on for what lies on no body (`BodyStencilFrame::drawFreeLines`
and the hovers of it), not for a body's own vertices.

Test: `tools/ui-sketch-behind-plate-test.sh`: a sketch's point 5 mm behind
the plate, plain and selected, leaves every pixel of the plate in the plate's
color, and the selected points on a face and on its edge are whole in the
isometric view at 1 mm per pixel and at the shallow angle at 10 mm; and in
perspective from 1.2 m the first point stays hidden while the other two lie
behind the eye.
