// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>

namespace mitcad::render {

// How often the rendered view shows the frames that refine it (mitcad#7903).
// Each is shown by a frame of the whole scene, as the bodies' depth under the
// image hides the overlays behind them (docs/rendering.md, "Overlays in
// depth"). Where that takes long (a large assembly, a software renderer) the
// view was drawn for most of the time a render took, and on the CPU the
// drawing took the processor from the render.

// A view's first frames are shown as they come: the denoised one at a lower
// resolution and the first at the view's.
constexpr int kPromptFrames = 2;
// The later ones take at most one part in so many of the time.
constexpr long long kFrameShare = 4;
// The longest a frame that has come waits.
constexpr long long kLongestFrameWaitMs = 5000;

// How long a frame that has come waits before it is shown, in ms, 0: not at
// all. `shown` frames of the view are shown already, the last one `sinceMs`
// ago; showing it and drawing the scene took `costMs`. A newer frame takes a
// waiting one's place, and a view's last frame does not wait (RenderMode).
constexpr long long frameWaitMs(int shown, long long costMs, long long sinceMs) {
  if (shown < kPromptFrames) {
    return 0;
  }
  const long long apart = std::clamp(costMs * kFrameShare, 0LL, kLongestFrameWaitMs);
  return std::max(0LL, apart - std::max(0LL, sinceMs));
}

} // namespace mitcad::render
