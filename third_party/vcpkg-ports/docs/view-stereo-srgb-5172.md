<!-- SPDX-License-Identifier: MIT -->
# The stereo pair in a framebuffer without sRGB: 5172

mitcad#5172, GitHub mitcad/Mitcad#1702: with View › Anaglyph 3D on, the
whole 3D view became darker, "as if the scene lighting had been
reduced". In the Dark theme the slate-blue background was near black and
the light grey faces dark grey.
Back to the [port's README](../README.md).

## Overview

- **5172** makes `OpenGl_View::drawStereoPair` encode the stereo pair to
  sRGB in its program when the framebuffer it draws into does not encode
  sRGB on writing, as `blitBuffers()` already does for the mono picture.
  A destination that does encode sRGB, a view that does not render in
  sRGB and the window's own back buffer are unchanged.

## The case

MitCad's view renders in sRGB (`OpenGl_Context::ToRenderSRGB()`) into
OCCT's scene FBOs (`useSystemBuffer` off), whose colour format is
`GL_SRGB8_ALPHA8`: they hold linear colours, encoded to sRGB as they are
written and decoded as they are sampled. The picture then goes into the
framebuffer Qt binds for `paintGL()`, an 8-bit RGBA one that OCCT is given
as its default FBO (`QtFrameBuffer` in `app/OcctViewer.cpp`), whose
`BindBuffer` says that it is not sRGB-ready (`SetFrameBufferSRGB(true,
false)`, as OCCT's Qt sample has it). The view's own EGL context on X11
with GLX (mitcad#2292) wraps its RGBA8 framebuffer the same way.

For the mono picture `blitBuffers()` sees that the context renders in sRGB
while the bound destination does not encode it (`ToRenderSRGB() !=
IsFrameBufferSRGB()`) and blits with the program that encodes
(`THE_SHIFT_sRGB`, `pow(1/2.2)`). The stereo pair is drawn by
`drawStereoPair()` instead, with the stereo programs of
`Graphic3d_ShaderManager::getStdProgramStereo`: the anaglyph program
converts from and to sRGB only when the context does not render in sRGB,
and the other stereo programs never do. Into a framebuffer without sRGB
the linear colours were written as they were, as if they were sRGB: a
grey of 0.5 came out at 0.21 (its luminance a fifth of the mono one),
the Dark theme's background (`#3b424d` to `#1c2027`) at about a tenth.
Mid greys and dark colours lose most, which is why the Dark theme showed
it most. The red/cyan filters (`Anaglyph_RedCyan_Optimized`) themselves
keep a grey grey: their rows sum to 1.0 for each output channel.

## 5172: the stereo program encodes for such a framebuffer

### 5172-tkopengl-stereo-pair-encoded-for-a-framebuffer-without-srgb

- `OpenGl_View::drawStereoPair` binds the stereo program with sRGB
  encoding when `ToRenderSRGB()` and the bound destination is not
  sRGB-active (`IsFrameBufferSRGB()` false), the condition of
  `blitBuffers()`. The window's back buffer, which OCCT binds without
  changing the sRGB state, keeps the program it had.
- `OpenGl_ShaderManager::BindStereoProgram(mode, theIsFallback_sRGB =
  false)` keeps both kinds of program; `clear()` and `UpdateSRgbState()`
  drop both.
- `Graphic3d_ShaderManager::getStdProgramStereo(mode,
  theIsFallback_sRGB)`: every stereo program writes its colour through
  `stereoSetFragColor()`, which with the flag clamps negative values (the
  optimized anaglyph filters give some at coloured edges, which the
  framebuffer clamps anyway) and encodes with `pow(1/2.2)`, as the blit
  program does; without it, it writes the colour unchanged. The program's
  id ends in `_gamma` with the flag, so that the context never shares one
  kind as the other.

With it the anaglyph's grey is the mono picture's grey, and a coloured
area keeps its luminance within about 1 % (the filters' rows weight the
channels a little differently): the Dark theme's background top computes
to 0.0535 against 0.0536 in linear light.

## Reports and tests

- No test with OCCT alone in `geometry/tests/`: the defect needs a view
  that renders into an application's framebuffer wrapped as not sRGB-ready,
  which those tests do not make.
- The test is MitCad's, through the real UI: `tools/ui-view-anaglyph-brightness-test.sh`
  (Linux: Qt's EGL context and GLX with the view's own EGL context),
  `app.ui-windows-view-anaglyph-brightness` and
  `app.ui-macos-view-anaglyph-brightness`, the shared script
  `tools/ui-scripts/view-anaglyph-brightness.mitcad-ui`: the background and
  the front face's mean luminance with Anaglyph 3D on within 5 % of the
  mono picture's, in the Dark theme in Shaded, Shaded with Visible Edges
  and Wireframe and in the Light theme.
- Report for OCCT: `drawStereoPair()` misses the sRGB case that
  `blitBuffers()` handles; a reproducer is a `V3d_View` with
  `Graphic3d_StereoMode_Anaglyph` drawn into an RGBA8 FBO wrapped as the
  default one with a `BindBuffer` that calls `SetFrameBufferSRGB(true,
  false)` (OCCT's Qt sample's wrapper): the anaglyph of a grey plane is
  darker than its mono picture, as dark as the linear value read as sRGB.
