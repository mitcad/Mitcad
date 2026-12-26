// SPDX-License-Identifier: MIT
#pragma once

// Interference: the volumes where bodies overlap.

#include <cstddef>
#include <utility>
#include <vector>

#include <Message_ProgressRange.hxx>

#include "mitcad/analysis/common.hpp"

namespace mitcad::analysis {

struct InterferenceOptions {
  // Overlaps smaller than this (mm^3) are not reported; bodies that only
  // touch have zero overlap.
  double min_volume = 1e-6;
  // Fuzzy tolerance of the boolean operation, mm (0: exact).
  double fuzzy = 0.0;
  // Keep the common solid of each pair (for display).
  bool keep_shapes = true;
};

// One interfering pair.
struct Interference {
  std::size_t first = 0; // indices into the body list, first < second
  std::size_t second = 0;
  double volume = 0.0;   // mm^3
  TopoDS_Shape common;   // the overlap, when kept
};

// What a check found.
struct InterferenceCheck {
  std::vector<Interference> pairs;
  // The pairs whose overlap could not be computed (mitcad#6392), as indices
  // into the body list, first < second: whether and how much they overlap is
  // not known, so they are never "no overlap".
  std::vector<std::pair<std::size_t, std::size_t>> uncomputed;
};

// Every pair of bodies whose solids overlap by more than `min_volume`.
// Pairs with disjoint bounding boxes are skipped without a boolean.
// A pair whose boolean finds nothing is asked again by points (mitcad#6097):
// where a point lies inside both bodies, more than 0.002 mm from the
// boundary of each, they overlap, and the pair is one of `uncomputed`, as
// is a pair whose boolean fails; the other pairs are still checked. Bodies
// that dip into each other by less touch.
// Throws Error when `range`'s user break stops the check (a cancelled model
// job, mitcad#2540: it is asked before each pair and inside each pair's
// boolean).
InterferenceCheck check_interferences(const std::vector<TopoDS_Shape>& bodies,
                                      const InterferenceOptions& options = {},
                                      const Message_ProgressRange& range = Message_ProgressRange());

// The same check for a caller that needs every pair's answer: throws Error
// too when a pair's overlap could not be computed.
std::vector<Interference> interferences(const std::vector<TopoDS_Shape>& bodies,
                                        const InterferenceOptions& options = {},
                                        const Message_ProgressRange& range = Message_ProgressRange());

// The room between two coaxial cylinders, `length` along `axis` from `origin`
// (mitcad#6575): where two mating cosmetic threads overlap. Without an inner
// cylinder when `inner` is zero.
struct Ring {
  Vec3 origin;
  Vec3 axis; // any length but zero
  double length = 0.0;
  double inner = 0.0; // radii, mm
  double outer = 0.0;
};

// An overlap split by rings.
struct WithoutRings {
  double excused = 0.0;   // mm^3 inside the rings
  double remaining = 0.0; // mm^3 outside them
  TopoDS_Shape shape;     // what is outside them
};

// `overlap` (Interference::common) without what of it lies in `rings`; rings
// that lie in each other count once. Each ring is taken larger, to all
// sides, by twice the largest tolerance of the overlap's vertices, edges and
// faces and a millionth of a millimetre, so that a wall of the overlap on a
// ring's own wall leaves no sliver, and by nothing else. Throws Error when
// that tolerance is above 0.001 mm (the rings would excuse more than they
// are), when a ring is degenerate, when a boolean fails, and when the
// volumes inside and outside do not add up to the overlap's. The overlap is
// left as it is.
WithoutRings without_rings(const TopoDS_Shape& overlap, const std::vector<Ring>& rings,
                           const Message_ProgressRange& range = Message_ProgressRange());

} // namespace mitcad::analysis
