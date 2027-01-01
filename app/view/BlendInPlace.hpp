// SPDX-License-Identifier: MIT
//
// A see-through color blended where OCCT draws it, in its pass of the opaque
// parts, with its opacity applied once whatever the view's anti-aliasing
// (mitcad#7964).
//
// Graphic3d_AlphaMode_MaskBlend blends in that pass. With an alpha cutoff
// from 0 to 1 OCCT also tests the alpha and, when the frame has samples, turns
// GL_SAMPLE_ALPHA_TO_COVERAGE on: an alpha of 0.2 then reached one sample of
// four or none, in a pattern of single pixels, and was blended there with 0.2
// once more. A cutoff above every alpha is OCCT's own value for "no cutoff"
// (OpenGl_MaterialState::HasAlphaCutoff): no test, no coverage mask, and the
// blending stays.
#pragma once

#include <limits>

#include <Graphic3d_AlphaMode.hxx>
#include <Graphic3d_Aspects.hxx>
#include <Standard_Handle.hxx>

namespace mitcad {

// `aspect` blended in place by its colors' alpha.
inline void blendInPlace(const occ::handle<Graphic3d_Aspects>& aspect) {
  aspect->SetAlphaMode(Graphic3d_AlphaMode_MaskBlend, std::numeric_limits<float>::max());
}

}  // namespace mitcad
