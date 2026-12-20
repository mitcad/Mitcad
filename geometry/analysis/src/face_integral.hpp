// SPDX-License-Identifier: MIT
#pragma once

// Internal: the integrals of a face with a surface, span by span.

#include <cstddef>
#include <optional>

#include <GProp_GProps.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>

namespace mitcad::analysis::detail {

enum class Integral { Volume, Surface };

// What a face's integration took, for the import's trace
// (MITCAD_IMPORT_TRACE, mitcad#4882): its surface's kind (GeomAbs_SurfaceType),
// the pieces of the direction integrated across and of the other one, its
// boundary curves, the points along them (each an integral across the face)
// and the surface points evaluated in all.
struct IntegralCost {
  int surface = 0;
  std::size_t across_pieces = 0;
  std::size_t along_pieces = 0;
  std::size_t curves = 0;
  std::size_t boundary_points = 0;
  std::size_t evaluations = 0;
  // Whether the integrals went across the face along its u parameter, and
  // the boundary points that lay outside the face's bounds by more than
  // OCCT's parametric confusion and were clamped to them (mitcad#5398's
  // probe).
  bool across_u = true;
  std::size_t clamped = 0;
};

// The direction the integrals go across the face: the one its surface needs
// fewer pieces in (Auto, what every measure uses), or always across u or v
// (for a probe comparing the two, mitcad#5398).
enum class Across { Auto, U, V };

// The volume integral (the solid the face bounds towards `at`, from its
// outward normal) or the surface integral of a face, about `at`: mass,
// centre and matrix of inertia, as OCCT's BRepGProp_Vinert and
// BRepGProp_Sinert give them. Empty for a face whose surface reaches to
// infinity, which this integration does not handle.
std::optional<GProp_GProps> integrate_face(const TopoDS_Face& face, const gp_Pnt& at, Integral integral,
                                           IntegralCost* cost = nullptr, Across across = Across::Auto);

// Both integrals of a face from one pass over its points (each surface
// point evaluated once for the two), each the same to the last bit as
// integrate_face gives it, and the volume integral of the face reversed
// (the same sums negated, as integrating the reversed face gives them):
// a body's measures before and after its solids are oriented, and its
// area, take one pass (mitcad#4882). Empty for a face reaching to infinity.
struct FaceIntegrals {
  GProp_GProps volume;
  GProp_GProps surface;
  GProp_GProps reversed_volume;
};
std::optional<FaceIntegrals> integrate_face_both(const TopoDS_Face& face, const gp_Pnt& at,
                                                 IntegralCost* cost = nullptr);

} // namespace mitcad::analysis::detail
