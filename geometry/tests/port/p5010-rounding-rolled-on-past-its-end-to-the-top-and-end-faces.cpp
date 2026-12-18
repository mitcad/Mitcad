// SPDX-License-Identifier: MIT
// Port patch 5010: a rounding whose contacts leave their faces just past
// its end vertex rolls on over both faces' surfaces, and the face at the end
// and the face beyond cut it, meeting on their common edge (mitcad#5010, a
// bar's end in a reported design).
//
// The bar: a box 10 x 10 x 10 with a round notch of radius 2 in its side
// y = 10 about the line x = 5, y = 10; the notch's corner edges rounded
// with 2 (cylinders tangent to the side and to the notch's wall); the
// notch's top outline chamfered by a cone about its axis (radius r = z -
// 6.1: 2 at z = 8.1, 3.9 at the top), made as a cut, which runs on over the
// corner cylinders onto the side wall and meets the top at x = 1.1 and
// 8.9, 1.1 short of the bar's ends. Then the cone's foot is rounded with 2:
// one chain over the side wall, a corner cylinder, the notch's wall, the
// other cylinder and the side wall, ending at those two vertices. Past
// each, the ball touching the side wall and the cone leaves the cone at the
// top before its contact with the side wall reaches the bar's end face.
// Without the patch the rounding gives an invalid solid (20 faces against
// 18); on the reported design's state it failed at that vertex ("BRep_Tool::
// no parameter on edge").
//
// The bodies stored in the files roll the ball on over the side's and the
// cone's surfaces and cut the rounding by the top (from where its contact
// leaves the cone, P1, up to P2 on the top's edge with the end face) and by
// the end face (from P2 down to P3, where its contact with the side wall
// reaches the end face): one face. Its centres: y = 8, z = sqrt((x - 5)^2 +
// 4) + 6.1 - 2 sqrt 2.
//
// Checks: valid and closed; at each end one face reaching the top's edge
// with the end face, its vertices P1, P2 and P3 where they lie on the
// rolling, every point of it 2 from the curve of the ball's centres, and
// both ends alike (the bar is symmetric about x = 5).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_Map.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kR = 2.; // the roundings' and the notch's radius

double face_area(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

bool closed(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> uses;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopAbs_Orientation o = e.Current().Orientation();
      if (BRep_Tool::Degenerated(TopoDS::Edge(e.Current())) || o == TopAbs_INTERNAL || o == TopAbs_EXTERNAL) {
        continue;
      }
      const int i = uses.FindIndex(e.Current());
      if (i == 0) {
        uses.Add(e.Current(), 1);
      } else {
        ++uses(i);
      }
    }
  }
  for (int i = 1; i <= uses.Extent(); ++i) {
    if (uses(i) != 2) {
      return false;
    }
  }
  return true;
}

// The edges of the shape (each once) whose middle passes the test.
template <class Test> std::vector<TopoDS_Edge> edges_at(const TopoDS_Shape& shape, Test test) {
  std::vector<TopoDS_Edge>                               out;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> seen;
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    if (!seen.Add(e.Current())) {
      continue;
    }
    const BRepAdaptor_Curve c(TopoDS::Edge(e.Current()));
    if (test(c.Value(0.5 * (c.FirstParameter() + c.LastParameter())))) {
      out.push_back(TopoDS::Edge(e.Current()));
    }
  }
  return out;
}

// The edges rounded with radius as MitCad's roundings are: the chains
// stopping where their edges turn, carried across notches.
TopoDS_Shape round_edges(const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& edges, double radius) {
  BRepFilletAPI_MakeFillet                               fillet(shape);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (const TopoDS_Edge& e : edges) {
    selected.Add(e);
  }
  fillet.StopChainsAtTurns(selected);
  for (const TopoDS_Edge& e : edges) {
    if (fillet.Contour(e) == 0) {
      fillet.Add(radius, e);
    }
  }
  fillet.CarryChainsAcrossNotches();
  try {
    fillet.Build();
  } catch (const Standard_Failure& failure) {
    std::printf("the rounding threw: %s\n", failure.what());
    return TopoDS_Shape();
  }
  if (!fillet.IsDone()) {
    std::printf("the rounding failed: %d faulty contours, %d faulty vertices\n",
                fillet.NbFaultyContours(),
                fillet.NbFaultyVertices());
    return TopoDS_Shape();
  }
  return fillet.Shape();
}

// The bar before the cone's foot is rounded.
TopoDS_Shape bar() {
  const TopoDS_Shape box   = BRepPrimAPI_MakeBox(gp_Pnt(0., 0., 0.), gp_Pnt(10., 10., 10.)).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(5., 10., -1.), gp::DZ()), kR, 12.).Shape();
  const TopoDS_Shape cut   = BRepAlgoAPI_Cut(box, notch).Shape();
  const TopoDS_Shape rounded =
    round_edges(cut,
                edges_at(cut,
                         [](const gp_Pnt& m) {
                           return std::abs(m.Y() - 10.) < 1e-6 && std::abs(std::abs(m.X() - 5.) - kR) < 1e-6;
                         }),
                kR);
  if (rounded.IsNull()) {
    return rounded;
  }
  // The cone r = z - 6.1 about the notch's axis, from z = 8 to 10.1, its
  // seam turned to the notch's back (-y), away from the vertices at the
  // ends: a seam through such a vertex is another corner.
  const TopoDS_Shape cone =
    BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(5., 10., 8.), gp::DZ(), gp_Dir(0., -1., 0.)), 1.9, 4., 2.1).Shape();
  return BRepAlgoAPI_Cut(rounded, cone).Shape();
}

// The ball's centre over x: 2 from the side wall and from the cone.
gp_Pnt centre(double x) {
  return gp_Pnt(x, 8., std::sqrt((x - 5.) * (x - 5.) + 4.) + 6.1 - 2. * std::sqrt(2.));
}

// The distance from p to the centres' curve, less the radius.
double off_rolling(const gp_Pnt& p) {
  double lo = p.X() - 4., hi = p.X() + 4.;
  for (int i = 0; i < 200; ++i) {
    const double a = lo + (hi - lo) / 3., b = hi - (hi - lo) / 3.;
    if (p.Distance(centre(a)) < p.Distance(centre(b))) {
      hi = b;
    } else {
      lo = a;
    }
  }
  return p.Distance(centre(0.5 * (lo + hi))) - kR;
}

// The rolling's points at the end xe (0 or 10): P1, where its contact
// leaves the cone at the top; P2, where it meets the top's edge with the
// end face; P3, where its contact with the side wall reaches the end face.
struct EndPoints {
  gp_Pnt p1, p2, p3;
};

EndPoints end_points(double xe) {
  const double sign = xe > 5. ? 1. : -1.;
  EndPoints    e;
  // P1: the cone's contact (c + R (-e_r + e_z) / sqrt 2) at z = 10, its
  // centre at z = 10 - sqrt 2.
  const double rc = 10. - std::sqrt(2.) - 6.1 + 2. * std::sqrt(2.);
  const double dx = std::sqrt(rc * rc - 4.);
  const gp_Pnt c1(5. + sign * dx, 8., 10. - std::sqrt(2.));
  e.p1 = gp_Pnt(c1.X() - std::sqrt(2.) * sign * dx / rc, 8. + std::sqrt(2.) * 2. / rc, 10.);
  // P3: the side wall's contact at x = xe.
  e.p3 = centre(xe).Translated(gp_Vec(0., kR, 0.));
  // P2: on the line x = xe, z = 10, 2 from the centres' curve; inside the
  // rolling (closer than 2) at y = 8, outside at y = 10.
  double lo = 8., hi = 10.;
  for (int i = 0; i < 200; ++i) {
    const double m = 0.5 * (lo + hi);
    (off_rolling(gp_Pnt(xe, m, 10.)) < 0. ? lo : hi) = m;
  }
  e.p2 = gp_Pnt(xe, 0.5 * (lo + hi), 10.);
  return e;
}

bool has_vertex_at(const TopoDS_Shape& shape, const gp_Pnt& p, double tol) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) <= tol) {
      return true;
    }
  }
  return false;
}

// The largest distance of a face's points (a grid of its parameters, the
// points inside it) from the rolling.
double face_off_rolling(const TopoDS_Face& face) {
  double u0 = 0., u1 = 0., v0 = 0., v1 = 0.;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface s(face);
  double                    worst = 0.;
  for (int i = 0; i <= 12; ++i) {
    for (int j = 0; j <= 12; ++j) {
      const double             u = u0 + (u1 - u0) * i / 12., v = v0 + (v1 - v0) * j / 12.;
      BRepClass_FaceClassifier classifier(face, gp_Pnt2d(u, v), 1e-9);
      if (classifier.State() != TopAbs_IN) {
        continue;
      }
      worst = std::max(worst, std::abs(off_rolling(s.Value(u, v))));
    }
  }
  return worst;
}

void test_rounding_rolled_on_to_the_top_and_end_faces() {
  const TopoDS_Shape shape = bar();
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  // The cone's foot: its edges below the top.
  const std::vector<TopoDS_Edge> foot = edges_at(shape, [](const gp_Pnt& m) {
    return m.Z() < 9.99 && std::abs(std::hypot(m.X() - 5., m.Y() - 10.) - (m.Z() - 6.1)) < 1e-6;
  });
  // (Seven: the seam splits the notch's edge, as in the lab's case.)
  std::printf("the cone's foot: %d edges\n", static_cast<int>(foot.size()));
  CHECK(foot.size() >= 5);
  const TopoDS_Shape result = round_edges(shape, foot, kR);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(closed(result));
  double areas[2] = {0., 0.};
  int    k        = 0;
  for (const double xe : {0., 10.}) {
    const EndPoints e = end_points(xe);
    std::printf("end x = %g: P1 (%.4f %.4f %.4f), P2 (%.4f %.4f %.4f), P3 (%.4f %.4f %.4f)\n",
                xe,
                e.p1.X(),
                e.p1.Y(),
                e.p1.Z(),
                e.p2.X(),
                e.p2.Y(),
                e.p2.Z(),
                e.p3.X(),
                e.p3.Y(),
                e.p3.Z());
    // The faces (not planes) with a vertex at P2.
    int         count = 0;
    TopoDS_Face end;
    for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Face face = TopoDS::Face(f.Current());
      if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Plane || !has_vertex_at(face, e.p2, 1e-3)) {
        continue;
      }
      ++count;
      end = face;
    }
    std::printf("  %d face(s) of the rounding at P2\n", count);
    CHECK(count == 1);
    if (count != 1) {
      continue;
    }
    areas[k] = face_area(end);
    const double off = face_off_rolling(end);
    std::printf("  its area %.4f mm2, within %.6f of the rolling\n", areas[k], off);
    CHECK(has_vertex_at(end, e.p1, 1e-3));
    CHECK(has_vertex_at(end, e.p3, 1e-3));
    CHECK(off <= 5e-4);
    ++k;
  }
  CHECK(k == 2);
  CHECK_NEAR_TOL(areas[0], areas[1], 1e-3);
}

} // namespace

MITCAD_PORT_TEST("5010", test_rounding_rolled_on_to_the_top_and_end_faces);
