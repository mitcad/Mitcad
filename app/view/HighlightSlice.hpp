// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>

namespace mitcad {

// How long a slice of a large selection's highlights is drawn before the
// event loop runs again (mitcad#1631), in ms, at least and at most; where
// the frames themselves take longer than that, the most.
constexpr long long kHighlightSliceLeastMs = 30;
constexpr long long kHighlightSliceMostMs = 200;
constexpr long long kHighlightSliceSlowMostMs = 1000;

// The slice's length after a frame of the whole scene that took `frameMs`
// (mitcad#5721). Each slice is shown by such a frame. Where one takes over a
// second (a large assembly under a software renderer), slices of 30 ms spent
// nearly all of the time on frames, and a window over a dense corner was
// drawn for minutes. A slice there works as long as its frame takes, up to
// kHighlightSliceMostMs, so that Esc or another selection still comes in
// soon; where frames are quick it stays at kHighlightSliceLeastMs. Frames of
// several seconds hold Esc up themselves: a slice is a quarter of such a
// frame, up to kHighlightSliceSlowMostMs (mitcad#6488), as 250 ms of
// highlights cut into two slices cost a second frame of twelve seconds.
constexpr long long highlightSliceMs(long long frameMs) {
  return std::max(std::clamp(frameMs, kHighlightSliceLeastMs, kHighlightSliceMostMs),
                  std::min(frameMs / 4, kHighlightSliceSlowMostMs));
}

} // namespace mitcad
