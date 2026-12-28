// SPDX-License-Identifier: MIT
#pragma once

// Outlines of faces seen along a direction (mitcad#1265): what Project of a
// curved face gives a sketch, the face as the sketch's normal sees it.
// Lengths are millimetres. The shapes are left as they are.

#include <string>
#include <vector>

#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sketch_ref.hpp"

namespace mitcad::geometry {

// The faces a face name resolves to seen along `direction`: their boundary
// edges as curves_of lists them (each edge once), except a seam edge that is
// not on the outline (where the face's normal is not at right angles to
// `direction` all along it, or the seam is seen end on, as a point), and
// then each face's silhouettes (face_silhouettes). Empty when nothing
// matches.
std::vector<ModelCurve> face_outline(const Shape& shape, const std::string& name, const gp_Dir& direction);

// The silhouettes of a face seen along `direction`: the curves on it along
// which its normal is at right angles to `direction`, clipped to the face.
// A cylinder or a cone has the generator lines where it turns away from the
// view (two of a whole one, as many of a part of one as its angle holds;
// none seen along its axis, or from inside a cone's angle), worked out
// exactly and clipped to the face's boundary; other curved faces have the
// outline edges OCCT's hidden line removal starts from (its contour search
// over the face, made into edges), whole and each once, without the hiding
// itself (mitcad#5041); a plane, and a face without a surface, none. A
// silhouette seen end on (a line along `direction`) is left out.
std::vector<ModelCurve> face_silhouettes(const TopoDS_Face& face, const gp_Dir& direction);

// The curves on a face where its draft along `direction` is `angle` (radians,
// between -90 and 90 degrees; mitcad#7003): where the face's normal out of
// the material has normal . direction = sin(angle), so that a positive angle
// is where the face narrows along the direction, as a positive draft does.
// At 0 they are face_silhouettes' curves, found the same way; a face whose
// draft is `angle` everywhere (a plane, a cone about the direction) has none.
// A cylinder's and a cone's are exact lines, those of a surface of revolution
// about the direction exact circles; those walked over another face are cubic
// B-splines within 0.0000001 mm of it (isocline_fit.hpp), not the outline
// edges' approximation. Throws when the search on a face fails.
std::vector<ModelCurve> face_isoclines(const TopoDS_Face& face, const gp_Dir& direction, double angle);

// face_isoclines of the faces the names resolve to, each face once in that
// order; no names: of every face of the shape, in its order. The curves of
// neighbouring faces that meet at an edge are not joined here.
std::vector<ModelCurve> isoclines(const Shape& shape, const std::vector<std::string>& faces,
                                  const gp_Dir& direction, double angle);

} // namespace mitcad::geometry
