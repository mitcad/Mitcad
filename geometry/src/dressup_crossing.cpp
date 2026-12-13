// SPDX-License-Identifier: MIT
#include "dressup_crossing.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRep_Tool.hxx>
#include <ChFi3d.hxx>
#include <ChFiDS_TypeOfConcavity.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

namespace mitcad::geometry::detail {

namespace {

// How far past the bend's radius a reach counts as crossing (mm): a
// distance equal to a rounding's radius, as both are typed, fits.
constexpr double kBendSlack = 1.0e-6;

// Points along an edge that is not a circle at which its bend is looked
// at (a circle bends alike everywhere).
constexpr int kBendSamples = 64;

} // namespace

std::optional<double> inward_bend_radius(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  // The edge as the face's boundary runs (its orientation in the face, the
  // face's own composed in): the face lies on its left, seen from the side
  // the face's normal (its orientation applied) points to.
  TopoDS_Edge on_face;
  int found = 0;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    if (ex.Current().IsSame(edge)) {
      on_face = TopoDS::Edge(ex.Current());
      ++found;
    }
  }
  if (found != 1) {
    return std::nullopt;
  }
  const gp_Ax3 position = surface.Plane().Position();
  gp_Vec normal = gp_Vec(position.XDirection()).Crossed(gp_Vec(position.YDirection()));
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  const BRepAdaptor_Curve curve(on_face);
  if (curve.GetType() == GeomAbs_Line) {
    return std::nullopt;
  }
  const bool reversed = on_face.Orientation() == TopAbs_REVERSED;
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  const int samples = curve.GetType() == GeomAbs_Circle ? 2 : kBendSamples;
  std::optional<double> smallest;
  for (int k = 0; k <= samples; ++k) {
    const double t = first + (last - first) * static_cast<double>(k) / static_cast<double>(samples);
    gp_Pnt point;
    gp_Vec d1;
    gp_Vec d2;
    curve.D2(t, point, d1, d2);
    const double speed2 = d1.SquareMagnitude();
    if (speed2 < 1.0e-24) {
      continue;
    }
    const gp_Vec along = d1 / std::sqrt(speed2);
    // The curvature vector (towards the bend's centre, 1 / radius long).
    const gp_Vec bend = (d2 - along * d2.Dot(along)) / speed2;
    const gp_Vec inward = normal.Crossed(reversed ? along.Reversed() : along);
    const double towards = bend.Dot(inward);
    if (towards > 1.0e-9) {
      const double radius = 1.0 / towards;
      smallest = smallest ? std::min(*smallest, radius) : radius;
    }
  }
  return smallest;
}

std::optional<CrossingBend> crossing_bend(const Shape& body, const std::vector<int>& chain,
                                          const std::function<double(int, int)>& reach) {
  std::optional<CrossingBend> worst;
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(chain.size()); ++e) {
    if (chain[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
      continue;
    }
    try {
      OCC_CATCH_SIGNALS
      const TopoDS_Edge& edge = body.edge(e);
      if (BRep_Tool::Degenerated(edge) ||
          ChFi3d::DefineConnectType(edge, body.face(faces[0]), body.face(faces[1]), 1.0e-4, false) !=
              ChFiDS_Convex) {
        continue;
      }
      for (std::size_t k = 0; k < 2; ++k) {
        const int f = faces[k];
        const double along = reach(e, f);
        if (!(along > 0.0)) {
          continue;
        }
        const std::optional<double> radius = inward_bend_radius(edge, body.face(f));
        if (!radius || along <= *radius + kBendSlack) {
          continue;
        }
        if (!worst || *radius / along < worst->radius / worst->reach) {
          CrossingBend bend;
          bend.edge = e;
          bend.face = f;
          bend.rounded = faces[1 - k];
          bend.reach = along;
          bend.radius = *radius;
          worst = bend;
        }
      }
    } catch (const Standard_Failure&) {
      continue;
    }
  }
  return worst;
}

} // namespace mitcad::geometry::detail
