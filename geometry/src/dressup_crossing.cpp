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
#include <Geom2d_Curve.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

namespace mitcad::geometry::detail {

namespace {

// How far past the bend's radius a reach counts as crossing (mm): a
// distance equal to a rounding's radius, as both are typed, fits.
constexpr double kBendSlack = 1.0e-6;

// Points along an edge that is not a circle at which its bend is looked
// at (a circle bends alike everywhere).
constexpr int kBendSamples = 64;

// The passes that look closer round the tightest of those points, and the
// points on each side of it in each.
constexpr int kBendPasses = 3;
constexpr int kBendFiner = 32;

} // namespace

std::optional<double> inward_bend_radius(const TopoDS_Edge& edge, const TopoDS_Face& face, bool swept) {
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane && !(swept && surface.GetType() == GeomAbs_SurfaceOfExtrusion)) {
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
  // The face's outer normal at a parameter of the edge; for a plane one and the
  // same, for a swept face from its surface under the edge.
  const bool flat = surface.GetType() == GeomAbs_Plane;
  gp_Vec plane_normal;
  if (flat) {
    const gp_Ax3 position = surface.Plane().Position();
    plane_normal = gp_Vec(position.XDirection()).Crossed(gp_Vec(position.YDirection()));
  }
  double curve_first = 0.0;
  double curve_last = 0.0;
  const occ::handle<Geom2d_Curve> under =
      flat ? occ::handle<Geom2d_Curve>() : BRep_Tool::CurveOnSurface(on_face, face, curve_first, curve_last);
  if (!flat && under.IsNull()) {
    return std::nullopt;
  }
  const auto normal_at = [&](double t) {
    gp_Vec normal = plane_normal;
    if (!flat) {
      const gp_Pnt2d uv = under->Value(t);
      gp_Pnt on;
      gp_Vec du;
      gp_Vec dv;
      surface.D1(uv.X(), uv.Y(), on, du, dv);
      normal = du.Crossed(dv);
      if (normal.Magnitude() < 1.0e-12) {
        return gp_Vec();
      }
      normal.Normalize();
    }
    return face.Orientation() == TopAbs_REVERSED ? normal.Reversed() : normal;
  };
  const BRepAdaptor_Curve curve(on_face);
  if (curve.GetType() == GeomAbs_Line) {
    return std::nullopt;
  }
  const bool reversed = on_face.Orientation() == TopAbs_REVERSED;
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  const int samples = curve.GetType() == GeomAbs_Circle ? 2 : kBendSamples;
  std::optional<double> smallest;
  double tightest = first;
  const auto look_at = [&](double t) {
    gp_Pnt point;
    gp_Vec d1;
    gp_Vec d2;
    curve.D2(t, point, d1, d2);
    const double speed2 = d1.SquareMagnitude();
    if (speed2 < 1.0e-24) {
      return;
    }
    const gp_Vec along = d1 / std::sqrt(speed2);
    // The curvature vector (towards the bend's centre, 1 / radius long).
    const gp_Vec bend = (d2 - along * d2.Dot(along)) / speed2;
    const gp_Vec inward = normal_at(t).Crossed(reversed ? along.Reversed() : along);
    const double towards = bend.Dot(inward);
    if (towards > 1.0e-9 && (!smallest || 1.0 / towards < *smallest)) {
      smallest = 1.0 / towards;
      tightest = t;
    }
  };
  for (int k = 0; k <= samples; ++k) {
    look_at(first + (last - first) * static_cast<double>(k) / static_cast<double>(samples));
  }
  // A wing's trailing edge bends within a small part of a step between these
  // points (mitcad#8064: 0.02 mm on an edge 31 long): round the tightest of
  // them again, closer each time.
  if (swept && curve.GetType() != GeomAbs_Circle) {
    double step = (last - first) / static_cast<double>(samples);
    for (int pass = 0; pass < kBendPasses && smallest; ++pass) {
      const double about = tightest;
      for (int k = -kBendFiner; k <= kBendFiner; ++k) {
        const double t = about + step * static_cast<double>(k) / static_cast<double>(kBendFiner);
        if (t >= first && t <= last) {
          look_at(t);
        }
      }
      step /= static_cast<double>(kBendFiner);
    }
  }
  return smallest;
}

std::optional<CrossingBend> crossing_bend(const Shape& body, const std::vector<int>& chain,
                                          const std::function<double(int, int)>& reach, bool swept) {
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
        const std::optional<double> radius = inward_bend_radius(edge, body.face(f), swept);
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
