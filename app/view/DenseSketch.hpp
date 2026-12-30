// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>

#include <QtGlobal>

namespace mitcad {

// From how many on the view spares itself a dense sketch's work done again
// (mitcad#6402, app/command-notes/dense-sketch-picks.md); fewer take no time
// to speak of.
constexpr std::size_t kDenseEntities = 5000;     // set aside with their sketch
constexpr std::size_t kDenseRegions = 64;        // likewise, and their highlights
constexpr std::size_t kDenseFeatureFaces = 5000; // highlighted after a double-click's time

// `usual`, or what MITCAD_TEST_DENSE_LEAST sets for all of them: a UI test
// goes the same way with a sketch of a few curves.
inline std::size_t denseLeast(std::size_t usual) {
  static const int set = qEnvironmentVariableIntValue("MITCAD_TEST_DENSE_LEAST");
  return set > 0 ? static_cast<std::size_t>(set) : usual;
}

} // namespace mitcad
