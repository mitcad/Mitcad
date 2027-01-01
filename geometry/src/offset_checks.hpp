// SPDX-License-Identifier: MIT
#pragma once

// What Offset Surface (mitcad#5408) and Thicken (mitcad#5488) measure when
// they check OCCT's offset of faces: a face's width for the message that
// the distance closes it, and the box an offset may reach. Internal to the
// geometry library; defined in surface_offsets.cpp.

#include <optional>
#include <string>
#include <vector>

#include <BRepOffset_MakeOffset.hxx>
#include <Bnd_Box.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

namespace mitcad::geometry {
class Shape;
} // namespace mitcad::geometry

namespace mitcad::geometry::detail {

// The narrowest width across a planar face: the smallest extent of the
// convex hull of points along its edges, measured in its plane; -1 for a
// face of another surface or one whose edges give no outline.
double planar_face_width(const TopoDS_Face& face);

// A length for a message: "2 mm", "0.45 mm".
std::string offset_length_text(double length);

// The box of a shape's exact geometry (not its tolerances).
Bnd_Box exact_box(const TopoDS_Shape& shape);

// Whether `inner` lies inside `outer` (an empty `inner` does).
bool box_inside(const Bnd_Box& inner, const Bnd_Box& outer);

// How far past the faces' box an offset's faces may reach, per unit of the
// distance. A face's offset lies the distance from it; where the
// intersection join meets two neighbours at a sharp edge their meeting
// line runs d / sin(half the angle) out: 23 d at an edge of 5°. A face
// reaching further is one OCCT left at the size it extends faces to while
// it trims them (about 10^7 mm): untrimmed.
constexpr double kOffsetReach = 23.0;

// Whether the kernel's offset has a shape and a history to read: it is done,
// or not done only because faces of it are left untrimmed (port patch 6514,
// mitcad#6514). The latter is no result: it tells which side the kernel took
// and which face the distance closes, and is refused after that.
inline bool offset_readable(const BRepOffset_MakeOffset& maker) {
  return maker.IsDone() || (maker.IsLeftUntrimmed() && !maker.Shape().IsNull());
}

// The words of a refusal of the kernel's offset for a face whose surface
// is only C0 continuous (BRepOffset_C0Geometry, mitcad#5969): `said` (the
// refusal's start, "offset surface: the faces could not be offset") and
// that a face has a crease, for the person; for agents `feature` ("offset
// surface") and the names of the faces among `faces` of `body` (all its
// faces when empty) whose surface is C0, painted. Offset Surface and
// Thicken blamed curvature for it, though the distance was a thousandth of
// the smallest radius.
std::string creased_offset_error(const Shape& body, const std::vector<int>& faces, const std::string& said,
                                 const std::string& feature);
// The smallest radius of curvature of `face` towards the side `distance`
// points to (along the face's normal, its orientation applied; against it
// when negative) where that radius is no more than |distance|: an offset by
// `distance` reaches or passes the face's center of curvature there and folds
// back over itself (mitcad#8090). Sampled over the face, its boundary
// included; none where the face is flatter than that everywhere.
std::optional<double> tight_radius(const TopoDS_Face& face, double distance);

// Whether `image`, an offset of `face` by `distance`, keeps a place where the
// offset passed the face's center of curvature: the image's normal is reversed
// there against the face's. The image's position does not tell it, as each of
// its points lies `distance` along the face's normal all the same: a cone
// offset past its axis is the mirrored cone on the other side. A tight place
// that the kernel trimmed off (the tip of a cone offset inward) is not kept.
bool keeps_folded(const TopoDS_Face& face, const TopoDS_Face& image, double distance, double tolerance);

// Refuses an offset or wall that passes the center of curvature of face
// `index` of `body`, in words and with the face painted: `feature` starts the
// message ("thicken") and `length` names what is too large ("thickness");
// `radius` is the face's smallest on that side and `reach` how far the offset
// goes there.
[[noreturn]] void refuse_tight_face(const Shape& body, int index, double radius, double reach,
                                    const std::string& feature, const std::string& length);

} // namespace mitcad::geometry::detail
