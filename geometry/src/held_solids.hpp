// SPDX-License-Identifier: MIT
#pragma once

// Whether a union holds the material of the solids it joins (mitcad#8094).
// Internal to the geometry library.

#include <cstddef>
#include <functional>
#include <memory>
#include <optional>
#include <vector>

#include <BRepClass3d_SolidClassifier.hxx>
#include <Bnd_Box.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/analysis/solid_lines.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// Solids that points are looked for in: each with its box, and what tells where
// a point lies to it, made when a point first falls in that box (making it goes
// through every face of the solid): lines through the point
// (analysis::SolidLines), and a classifier.
class HeldSolids {
public:
  HeldSolids() = default;
  explicit HeldSolids(const TopoDS_Shape& shape) { add(shape); }
  HeldSolids(HeldSolids&&) noexcept = default;
  HeldSolids& operator=(HeldSolids&&) noexcept = default;
  HeldSolids(const HeldSolids&) = delete;
  HeldSolids& operator=(const HeldSolids&) = delete;

  // The solids of `shape`, beside those there are.
  void add(const TopoDS_Shape& shape);

  // Whether the point lies in one of the solids or within `on` (mm) of one. A
  // point the kernel fails to classify counts as held: a check does not make a
  // result wrong where it cannot tell. The classifier is asked only where the
  // lines do not say that a solid holds the point: it alone tells a point on
  // the boundary from one outside.
  bool holds(const gp_Pnt& point, double on = 1.0e-6);

  // Whether the point lies inside one of the solids, not on its boundary. A
  // point the kernel fails to classify, or a solid turned inside out, does not
  // count.
  bool encloses(const gp_Pnt& point);

private:
  struct Part {
    TopoDS_Shape solid;
    Bnd_Box box;
    std::optional<analysis::SolidLines> lines;
    std::unique_ptr<BRepClass3d_SolidClassifier> classifier;
    std::optional<bool> turned; // inside out, found when first asked
  };
  std::vector<Part> m_parts;
};

// How many points leaves_out, loses_part and HeldSolids::holds gave to a solid
// classifier since the program began, on all threads (for the tests). It searches
// the whole of each free-form face again for every point, so that nearly all are
// to be told by lines.
std::size_t points_classified();

// Whether `result`, the solids of a union that joins `shape`, holds nothing of
// one of its solids but what lies in the other shapes the union joins
// (`elsewhere` tells whether a point lies in or on one of them). A union holds
// every point inside each shape it joins, so the solid was left out.
//
// The points are taken inside the solid, a little below its faces all round
// it: a pipe that runs along a thin wall lies in the wall with one side and
// outside it with the other, and the points on its axis lie on the wall's own
// face, where the wall alone holds them (missing_inputs asks two such points).
// Left out needs two points at least that lie in none of the other shapes, and
// the union holding none of those found. A solid that lies in the others as a
// whole has none, and is not left out. `reach`: how far (mm) the union may
// have moved a face (its fuzzy value, or the largest one tried).
bool leaves_out(const TopoDS_Shape& shape, const std::function<bool(const gp_Pnt&)>& elsewhere, HeldSolids& result,
                double reach);

// Whether `result`, the solids of a union that joins `shape`, lacks a part of
// one of its solids (mitcad#8088): a union holds every point inside each shape
// it joins, so two points at least that lie in the solid and farther than
// `reach` (mm) from the union tell it. Twelve ribs joined to a rail are one
// body, which a union that loses one of them still holds nearly whole, as it
// does a rib of which the stub in the rail is left: neither is left out
// (leaves_out).
//
// The points are taken below the faces that the union did not keep as they
// were, all over each. `copy`: the shape as the union was given it, its faces
// in the order of the shape's; `kept`: the faces of the union. `reach`: as
// leaves_out's; the shape's own tolerances count too. `lacking`: gets the points
// that tell it, for a trace.
bool loses_part(const TopoDS_Shape& shape, const TopoDS_Shape& copy, const ShapeMap& kept, HeldSolids& result,
                double reach, std::vector<gp_Pnt>* lacking = nullptr);

// Whether `result`, a union of `shapes`, has a face inside itself
// (mitcad#8088): a face with material of the shapes right on both of its
// sides bounds nothing. The kernel left such a one, the piece of a pipe's flat
// end that a rib ending there covers, and the union was valid and held all
// material, but edges of it had three faces.
//
// Only faces at an edge of three or more faces or of a single one, those that
// are in the result twice and those the kernel itself marks as internal are
// looked at: a union seldom has any. Bodies that touch
// along an edge have such an edge too, with material on one side of each face,
// and two bodies a narrow slit apart have none in the slit: the points beside
// a face are taken from 1e-5 to 1e-3 mm from it, and all must lie inside a
// shape. Nor does a point count where the shapes only touch along a line, their
// faces tangent there: the kernel makes a face they share of the band where
// they are nearer than its tolerance, and beside it a slit opens on both sides.
// Taken for a face inside, it would make the exact union of a funnel and the
// ribs standing on its wall a wrong one, and a fuzzy one closes the slits and
// joins them. False where one of the shapes has such a face itself.
bool has_inner_faces(const TopoDS_Shape& result, const std::vector<TopoDS_Shape>& shapes);

// `result`, a union of `shapes`, without the faces it has inside itself
// (has_inner_faces) and without those that hang on them inside it. The kernel
// left such faces in the solid twice, once for either side: a wall of no
// thickness, which bounds nothing, so that without it the solid is the union
// exactly. Every other face, edge and vertex is the union's own. None where
// there is no such face, or where a shell of what is left is not closed: then
// more is wrong with the union than these faces.
std::optional<TopoDS_Shape> without_inner_faces(const TopoDS_Shape& result, const std::vector<TopoDS_Shape>& shapes);

} // namespace mitcad::geometry::detail
