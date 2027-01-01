// SPDX-License-Identifier: MIT
#pragma once

// The bodies of port tests 8074 and 8293: a round wall, a boss's or a hole's, across a flat
// strip between two slight slopes, all of its foot or mouth rounded or chamfered. The ridges
// between the strip and the slopes meet the wall `at` degrees from the strip's middle.
// Where the seam of the wall lies is of no account to the shape, so each body is held
// against the one with its seam at 90 degrees, on a slope and far from the ridges.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_Map.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace port {
namespace two_slopes {

inline constexpr double kDegree = 0.017453292519943295;

enum class Wall { Boss, Hole };
enum class Kind { Round, Bevel };

struct Body {
  Wall   wall    = Wall::Boss;
  double at      = 0.0; // degrees from the strip's middle to a ridge, on the wall
  double radius  = 30.0;
  double slope   = 9.0;  // degrees; below 0 the slopes rise, two valleys in place of ridges
  double size    = 1.27; // of the rounding or the chamfer
  double on_wall = 0.0;  // the chamfer's distance on the wall, where it is another one
};

struct Dressed {
  bool   valid    = false;
  int    faces    = 0;
  double change   = 0.0; // of the volume
  double smallest = 0.0; // the area of the smallest face
};

// The strip's half width, and the top over y: flat to the ridges, then falling.
inline double half_of(const Body& body) { return body.radius * std::sin(body.at * kDegree); }

inline double top_at(const Body& body, double y) {
  return -std::max(std::abs(y) - half_of(body), 0.0) * std::tan(body.slope * kDegree);
}

inline TopoDS_Shape made(const Body& body, double seam) {
  const double               half = half_of(body), side = body.radius * 5.0 / 3.0;
  const double               low  = top_at(body, side);
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-side, -half, 0.0));
  outline.Add(gp_Pnt(-side, half, 0.0));
  outline.Add(gp_Pnt(-side, side, low));
  outline.Add(gp_Pnt(-side, side, -30.0));
  outline.Add(gp_Pnt(-side, -side, -30.0));
  outline.Add(gp_Pnt(-side, -side, low));
  outline.Close();
  const TopoDS_Shape roof =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(2.0 * side, 0.0, 0.0)).Shape();
  const bool         boss = body.wall == Wall::Boss;
  const gp_Ax2       axis(gp_Pnt(0.0, 0.0, boss ? -25.0 : -40.0),
                    gp_Dir(0.0, 0.0, 1.0),
                    gp_Dir(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0));
  const TopoDS_Shape round = BRepPrimAPI_MakeCylinder(axis, body.radius, boss ? 45.0 : 60.0).Shape();
  return boss ? BRepAlgoAPI_Fuse(roof, round).Shape() : BRepAlgoAPI_Cut(roof, round).Shape();
}

inline double smallest_face_of(const TopoDS_Shape& shape) {
  double smallest = 1e30;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps area;
    BRepGProp::SurfaceProperties(it.Current(), area);
    smallest = std::min(smallest, area.Mass());
  }
  return smallest;
}

// The round wall beside `edge`.
inline TopoDS_Face wall_beside(const TopoDS_Shape& shape, const TopoDS_Edge& edge) {
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(face.Current())).GetType() != GeomAbs_Cylinder) {
      continue;
    }
    for (TopExp_Explorer it(face.Current(), TopAbs_EDGE); it.More(); it.Next()) {
      if (it.Current().IsSame(edge)) {
        return TopoDS::Face(face.Current());
      }
    }
  }
  return TopoDS_Face();
}

// The body with all of its wall's foot or mouth dressed, the wall's seam at `seam` degrees.
inline Dressed dressed(const Body& body, Kind kind, double seam) {
  const TopoDS_Shape             plain = made(body, seam);
  const std::vector<TopoDS_Edge> rim   = edges_where(plain, [&body](const gp_Pnt& mid) {
    return std::abs(std::hypot(mid.X(), mid.Y()) - body.radius) < 1e-4
           && std::abs(mid.Z() - top_at(body, mid.Y())) < 1e-4;
  });
  CHECK(rim.size() == 5); // two arcs on the strip, two on the slopes, one of them in two at the seam
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given; // (a chain ends where it turns)
  for (const TopoDS_Edge& edge : rim) {
    given.Add(edge);
  }
  TopoDS_Shape shape;
  if (kind == Kind::Bevel) {
    BRepFilletAPI_MakeChamfer chamfer(plain);
    chamfer.SetTangentEdges(true);
    chamfer.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : rim) {
      if (chamfer.Contour(edge) != 0) {
        continue;
      }
      if (body.on_wall > 0.0) {
        chamfer.Add(body.on_wall, body.size, edge, wall_beside(plain, edge));
      } else {
        chamfer.Add(body.size, edge);
      }
    }
    shape = built(chamfer, "chamfer");
  } else {
    BRepFilletAPI_MakeFillet fillet(plain);
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : rim) {
      if (fillet.Contour(edge) == 0) {
        fillet.Add(body.size, edge);
      }
    }
    shape = built(fillet, "fillet");
  }
  Dressed result;
  result.valid = valid(shape) && count_of(shape, TopAbs_SOLID) == 1;
  if (result.valid) {
    result.faces    = count_of(shape, TopAbs_FACE);
    result.change   = volume_of(shape) - volume_of(plain);
    result.smallest = smallest_face_of(shape);
  }
  return result;
}

// With the seam at each of `seams` the body is the one with the seam at 90 degrees, which
// is given back. That one's seam cuts a blend in two faces; where the two are joined there
// is one face fewer, and more than its number would be faces of their own at the corners.
// No face of these bodies is under 1 mm2, a corner's was 0.15.
inline Dressed same_as_far_from_the_ridges(const Body& body, Kind kind, const std::vector<double>& seams) {
  const Dressed distant = dressed(body, kind, 90.0);
  CHECK(distant.valid);
  CHECK(distant.faces == (body.wall == Wall::Boss ? 16 : 15));
  for (const double seam : seams) {
    const Dressed close = dressed(body, kind, seam);
    std::printf("%s %s, slopes of %g, ridges at %g, seam at %g: %d faces, the smallest %.4f, %.6f mm3; far: %d, %.6f\n",
                body.wall == Wall::Boss ? "boss" : "hole", kind == Kind::Bevel ? "chamfered" : "rounded", body.slope, body.at,
                seam, close.faces, close.smallest, close.change, distant.faces, distant.change);
    CHECK(close.valid);
    CHECK(std::abs(close.change - distant.change) <= 1e-4 * std::abs(distant.change));
    CHECK(close.faces == distant.faces || close.faces == distant.faces - 1);
    CHECK(close.smallest > 1.0);
  }
  return distant;
}

} // namespace two_slopes
} // namespace port
