// SPDX-License-Identifier: MIT
#pragma once

// Pipes and sweeps that pass through themselves (mitcad#1697): a profile
// that reaches past the centre of a bend of its path, a straight piece too
// short for the miters at its ends, or a path that comes back near itself
// sweeps a solid whose sides cross. The sweep is built in pieces instead,
// cut where it folds, each piece a sound solid, and the pieces are fused
// (OCCT's boolean union), so that the material they share counts once.
// Internal to the geometry library.

#include <cstddef>
#include <functional>
#include <optional>
#include <vector>

#include <gp_Ax1.hxx>

#include "bend_reach.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/shape.hpp"
#include "spine.hpp"

namespace mitcad::geometry::detail {

// A profile swept along a spine: its loops (the outer one first, then its
// holes) where the profile lies, and the names of its caps at the spine's
// start and at its end.
struct SweptProfile {
  std::vector<NamedWire> loops;
  NameList first;
  NameList last;
};

// (mitcad#8169) The motion along a helix: about its axis, rising `pitch` (above 0)
// a turn, whichever way it winds.
struct Screw {
  gp_Ax1 axis;
  double pitch = 0.0;
};

// How the profiles are swept: along `spine` (the part of the path swept),
// lying at arc length `at` along it, round the whole closed spine when
// `around`, turned by `mode`, the surfaces within `tolerance`, the spine's
// corners joined as `corners` asks. `what` names the result in errors.
struct FoldedSweep {
  const Spine* spine = nullptr;
  double at = 0.0;
  bool around = false;
  PipeMode mode;
  double tolerance = 1.0e-4;
  PipeCorners corners = PipeCorners::Mitered;
  const char* what = "the sweep";
  // (mitcad#6957) What reaches the center of a bend, in the refusal.
  const char* profile = "the profile";
  // (mitcad#7059, mitcad#7065) Whether folds in a bend are looked for also
  // where the profile's frames are not known to the pieces (below), as they are
  // looked up from the kernel's then, and one that is not built in pieces is
  // told (UnfoldedSweep::fold), as the kernel's check of the sweep in one piece
  // does not see it. A pipe does not ask: the model warns of its bends.
  bool tell_folds = false;
  // The mode's constant binormal is one asked for, which can lean from the
  // plane of the path. (Else it is the normal of that plane, or the axis of
  // the helix the path is, mitcad#7065.)
  bool asked_binormal = false;
  // (mitcad#8169) The path is one helix, and the mode turns the profile about its
  // axis as it runs: the profile moves as a screw.
  std::optional<Screw> screw = std::nullopt;
};

// What the sweep gave: the solid (unfinished names), and whether it was
// built in pieces where it passes through itself. (mitcad#7065) `fold`: where
// it still passes through itself, built in one piece: a sound solid by the
// kernel's check, of positive volume, which the caller never gives without a
// word (keep_folded). Only of a sweep that asks (FoldedSweep::tell_folds).
struct UnfoldedSweep {
  ShapePtr shape;
  bool resolved = false;
  std::optional<BendFold> fold = std::nullopt;
};

// The information a solid built in pieces carries (Shape::infos; the
// model's `sweeps::FOLDS_RESOLVED` is the same text).
inline constexpr const char* kFoldsResolved =
    "the swept profile passes through itself along the path; it was built in pieces joined into one solid";

// The profiles swept along the spine. Where they pass through themselves
// (above), and where `whole` (the sweep in one piece, as it is built
// without this) fails, the sweep is cut there and built in pieces whose
// union is the result. Elsewhere, and where the spine's frames are not
// known here, `whole`: they are known along a constant binormal (a path
// in one plane, a lone helix), and (mitcad#1708) along the corrected
// Frenet frame of a spine of lines and circular arcs, or of any spine for
// profiles that are circles about the path (also along frames carried
// along it, mitcad#3489). (mitcad#1709) A round profile
// along a tight bend of another curve in one plane, tightest at one point
// inside it, is built as the tube its rim sweeps up to where that tube
// meets itself, sewn into one solid; along a path in no plane (a tight
// bend of a helix between straight legs) likewise, where the crease's
// corners lie at the path's joints. (mitcad#6957) A profile
// that reaches to the axis of a circular arc and not past it (within
// kAxisTouch) is turned about the axis whole; it does not pass through
// itself (`resolved` false). (mitcad#7069) A profile that leans to the path
// folds where it reaches past the foot of the perpendicular from a bend's axis
// to its plane, before it reaches the bend's center; it is not built in pieces.
// Throws a refusal in words, with a place, where
// the sweep folds and neither way builds it, and where it is not built and
// the profile reaches the center of a bend (bend_refusal: the bend's radius
// and how far the profile reaches).
// (mitcad#7739) A path that comes back near itself is cut only so that no piece
// does; where those pieces make no sound solid, at its corners as well.
// (mitcad#8169) A profile in a plane through the axis of the helix it follows
// (`screw`), no higher than the pitch, does not meet itself: one piece.
// `retry_whole` can try a different frame where the sweep in one piece
// fails, if there is no fold or near return or the frames are not known; it
// tells the folds of what it gives itself.
// (mitcad#7059) Where the frames are not known here (guide surfaces, the
// Frenet frame, an auxiliary curve, a fixed binormal, a curve in no plane
// under a profile that is not round) and the sweep asks for it
// (`tell_folds`), the profile's copies as the kernel places them tell
// whether it folds in a bend (framed_copies.hpp). It is built in pieces where
// frames known here sweep the same solid (a frame that keeps its angle to the
// path's plane, a round profile), and in one piece elsewhere (`fold`).
UnfoldedSweep swept_resolving_folds(const FoldedSweep& sweep, const std::vector<SweptProfile>& profiles,
                                    const std::function<ShapePtr()>& whole,
                                    const std::function<ShapePtr()>& retry_whole = {});

// (mitcad#1788) How many times a sweep has run OCCT's check for its faces
// crossing each other in this process: a test sees that a path coming back
// closer to itself than its profile is wide skips it.
std::size_t faces_crossing_checks();

} // namespace mitcad::geometry::detail
