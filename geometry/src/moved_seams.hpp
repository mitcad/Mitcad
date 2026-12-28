// SPDX-License-Identifier: MIT
#pragma once

// Seams moved away from a tool body (mitcad#3678).
//
// A face that goes once round an axis (the side of a revolved profile, a
// cylinder, cone, sphere or torus between two boundary loops that each go
// round the axis) has a seam edge: the line where its surface closes on
// itself, which the face uses on both of its sides. A tool body whose face
// lies on such a face across that line (the foot of an emboss or rib
// turned there by a Circular Pattern, a face of the body copied onto
// itself a quarter turn away) leaves the geometry kernel's boolean an
// invalid result: it takes the seam for an edge lying on the tool's face
// and builds the faces on both sides of it wrong (invalid_result.hpp's
// tool_along_seam). The same boolean with the face's seam elsewhere is
// right: the face is the same set of points whichever line of it is the
// seam. The boolean (boolean.cpp's run_operation) makes an exact join, cut
// or intersection whose result is invalid again on the bodies with such
// seams moved away from the tool body, before it refuses.

#include <exception>
#include <new>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <Standard_OutOfMemory.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// A copy of `target` whose faces that go once round an axis (above) and
// whose seam the tool body comes within kNearSeam of have the seam moved
// to the middle of the widest range of angles about the axis that neither
// the tool body nor the face's own holes reach: the face rebuilt on its
// surface turned about the axis by that angle (the same points,
// parameterized from there on), the edges of its two loops where the new
// seam meets them split in two (in the neighbouring faces too), the old
// seam edge gone, the faces' names kept. Null when no face is such, or
// none could be rebuilt valid (a face with a hole across every free
// angle, a loop that does not go round the axis once, a tool round the
// axis).
ShapePtr seams_moved_from(const Shape& target, const Shape& tool);

// (mitcad#4417) A copy of `body` whose faces that go once round an axis
// and have, beside their seam edge, an edge they use once lying along the
// seam's line (a cylinder or a drafted cylinder's cone cut flat along that
// line down to a step: the seam below the step, the cut's edge above it,
// one vertex between them) have the seam moved away from that edge as
// seams_moved_from moves it from a tool body. The geometry kernel's wall
// of such a body (Shell) failed with either face at the cut removed: the
// offset of the step and the cut face moves the corner off the line, and
// the wall's edges crossed the seam at the vertex they all share. The edge
// runs along the line (mitcad#4918): a speck of an edge across it at the
// seam's end (an arc of a boss's foot under a tenth of a micrometre long,
// where the boss touches a closed side at the side's closing point) is no
// such edge; moved for it, the boss's seam left the kernel's Rounded wall
// invalid. Null when no face is such or none could be rebuilt.
ShapePtr seams_moved_from_lone_edges(const Shape& body);

// (mitcad#4662) A copy of `body` whose faces that go once round an axis
// and have their own edges within `distance` of their seam (a notch cut
// into the rim of a half torus a fraction of a millimetre from the seam,
// or across it, splitting the seam in two) have the seam moved, as
// seams_moved_from moves it from a tool body, to the free angle nearest a
// quarter turn from those edges, and the edges that meet at the old seam's
// vertices joined where two between the same two faces continue each
// other there (a rim edge shorter than the wall left between the old
// seam's end and the notch's corner is gone). The seam may be in pieces:
// the face's other edges then close into its two loops end to end. A seam
// is an edge the face uses twice, on p-curves a turn apart, not any edge
// with two p-curves on the surface (a rim between two faces on one torus
// surface has them too). The geometry
// kernel's closed inward offset of such a body (Shell, the wall `distance`
// thick) failed: the notch's wall, offset, grows across the seam. The
// same body with the seam a quarter turn away is shelled; with the seam on
// the opposite side it was not shown to be. Before the seams move, two
// faces on one surface round an axis, without seams, that meet only along
// the surface's line at u = 0 are made one (rebuilt on the surface turned
// to an angle neither reaches, the edges at the line's ends joined, both
// faces' names on it): Offset Face's cell, cut through by the notch beside
// the seam, leaves its band split there into a face and a strip between
// the notch and the line narrower than the wall. Null when nothing was
// merged or moved. With `trace`, a line for each merge and each face looked at
// (its surface, its seam's pieces, the edges found near it, where the seam
// went or why it could not be moved) is added to it.
ShapePtr seams_moved_from_near_edges(const Shape& body, double distance, std::string* trace = nullptr);

// (mitcad#6375) Of `faces` (indices into the body), those that go once
// round an axis and whose seam ends at a corner of their outline: a vertex
// where more than one other face meets the face (a tooth's side and the
// floor beside it, on the inner wall round which the teeth of a cutter
// stand), not a point of one rim. `beside`: the other faces that meet at
// those corners.
struct CorneredSeams {
  std::vector<int> faces;
  std::vector<int> beside;
};
CorneredSeams seams_at_corners(const Shape& body, const std::vector<int>& faces);

// (mitcad#6375) A copy of `body` whose faces of `faces` with a seam that
// ends at a corner (seams_at_corners) have it moved, as seams_moved_from
// moves it, to the middle of the widest range between two neighbouring
// corners of their outline, and the rim edges that meet at the old seam's
// end joined: the same points, every face under its number and names. A
// draft keeps the body's edges and corners. The seam of the drafted face
// stays in one plane through the axis, but the corner, where a side plane
// beside the axis meets the drafted face, moves round the axis: with the
// seam ending there the geometry kernel's draft put the corner on the
// seam's line, off the side plane, and its result was invalid. With the
// seam's end inside an edge, corner and seam each go to their own place.
// Null where no face is such, or none could be rebuilt. `trace` gets what
// was done with each face.
ShapePtr seams_moved_off_corners(const Shape& body, const std::vector<int>& faces, std::string* trace = nullptr);

// (mitcad#6955) A copy of `body` whose faces of `faces` have their seam
// moved, as seams_moved_off_corners moves it, but off every edge they share
// with another face of `beside` (the two faces beside the edges a fillet or
// chamfer dresses) too: to the middle of the widest range between two
// neighbouring corners of their outline that no such edge reaches. Two round
// extrusions from one sketch of two crossing circles, one on the other: each
// side is merged from the pieces of its circle, and the merge puts the
// side's seam on the line between two pieces, which ends where the circles
// cross, at the end of the concave arc between the two. Moved so, the lower
// side's seam lies under the overhang and the upper side's away from the
// arc, where a side extruded from a whole circle may have it. The faces keep
// their numbers and names. Null where none could be rebuilt.
ShapePtr seams_moved_off_edges_beside(const Shape& body, const std::vector<int>& faces,
                                      const std::vector<int>& beside, std::string* trace = nullptr);

// (mitcad#5417) A copy of `body` whose faces lie on a surface round an axis
// (as above) across the line where the surface closes on itself without
// going round the axis (a cap cut out of a cone over the cone's seam line:
// one closed edge, no seam edge, its curve on the surface running from one
// side of the line to the other; the merge after a boolean leaves such a
// face on the surface trimmed to one turn around it, which is taken for the
// whole surface) are rebuilt on their surface, periodic, turned about the
// axis so that the line lies opposite the face's middle: the same
// edges and vertices, each edge's curve on the face moved by the turn, the
// faces' names and the open edges' names kept. The face is the same set of
// points wherever the line lies. The geometry kernel's split of such a
// face by a tool face on the same surface (Trim Surface's large cap cut by
// a smaller one, both cut from one cone across its seam line) left the
// result invalid, its two loops crossing each other, where the tool face's
// closed edge started beside the line and crossed it partway along; with
// the line away from both faces neither edge crosses it. Trim Surface
// makes a trim that fails or whose result is invalid again on its body and
// tool body turned so, before it refuses.
// Null when no face is such, or none could be rebuilt valid.
ShapePtr patches_turned_off_seams(const Shape& body);

// (mitcad#5417) A line on stderr about the faces turned off their seam
// lines, with the environment variable MITCAD_SEAM_TURN_TRACE set.
bool seam_turn_tracing();
void seam_turn_trace(const std::string& line);

// (mitcad#5417) `attempt()`'s result; where it throws (anything but a
// cancel request or a lack of memory), the result of `turned()`, the same
// operation on its inputs turned by patches_turned_off_seams, which gives
// none where nothing turned. The first failure stands where nothing turned
// or the second try throws too.
template <typename Attempt, typename Turned>
auto with_patches_turned_on_failure(Attempt&& attempt, Turned&& turned) -> decltype(attempt()) {
  using Result = decltype(attempt());
  try {
    return attempt();
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception& first) {
    // (OCCT's Standard_Failure is a std::exception too.)
    if (seam_turn_tracing()) {
      seam_turn_trace(std::string("first try failed: ") + first.what());
    }
    std::optional<Result> second;
    try {
      second = turned();
      if (!second && seam_turn_tracing()) {
        seam_turn_trace("no face turned: no second try");
      }
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const std::bad_alloc&) {
      throw;
    } catch (const std::exception& failure) {
      if (seam_turn_tracing()) {
        seam_turn_trace(std::string("second try failed: ") + failure.what());
      }
      second.reset();
    }
    if (second) {
      return std::move(*second);
    }
    throw;
  }
}

} // namespace mitcad::geometry::detail
