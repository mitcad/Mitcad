// SPDX-License-Identifier: MIT
// Port patch 4585: two roundings of one radius meeting at a vertex where
// both their pieces are one ball that stays put on an earlier rounding of
// that radius (mitcad#4585, a bar's notch corners in a reported design).
//
// The bar: a box 60 x 10 x 10 with a round notch of radius rn in its side
// y = 10 about the line x = 30, y = 10; the notch's corner edges rounded
// with r (cylinders Y of radius r tangent to the side and to the notch's
// wall); the side's top edge and the notch's top arc chamfered by c,
// made as cuts (a plane P and a cone C about the notch's axis, meeting at
// a mitre that runs down to Y). Then the chamfer's foot is rounded with r:
// the side's edges with P and the notch wall's edge with C, each chain
// going on over Y's edge with P (or C) up to the vertex V where the mitre
// meets Y. Over Y the ball's centre stays at one point O on Y's axis, r
// from P and from C: both chains' pieces at V lie on one sphere. Without
// the patch the corner of the two blends fails (LProp_NotDefined) and the
// rounding has no result.
//
// The corner is the rolling ball's, as the reported design's stored body
// has it (mitcad#4932): the side chain's ball rolls on past O on P and on
// the notch's wall until its contact with P reaches the mitre (at M); the
// notch chain's torus runs on past its section through O until it meets
// that rolling (from the wall's end to Qt on its contact with C); the
// rolling, cut by the torus and by C, closes the corner.
//
// Checks, each size, one notch corner and both, the edges given each way
// round: valid and closed; at each corner one face on the ball's sphere,
// as large as the side chain's piece over Y when the side is rounded
// alone (the sphere covers the whole of Y's top), Y's faces ending at the
// ball's equator; the mitre's end (the patch's corner on it) at M, the
// point where the rolling's contact with P reaches the mitre; the torus's
// end on C at Qt, where its contact with C leaves the rolling; the patch on
// the rolling (r from the curve of its centres) and tangent to the sphere
// along their edge; the same change of volume both ways round.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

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

struct Size {
  double r;  // the roundings' radius
  double rn; // the notch's radius
  double c;  // the chamfer
};

// The bar before the chamfer's foot is rounded.
TopoDS_Shape bar(const Size& s) {
  const TopoDS_Shape box   = BRepPrimAPI_MakeBox(gp_Pnt(0., 0., 0.), gp_Pnt(60., 10., 10.)).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(30., 10., -1.), gp::DZ()), s.rn, 12.).Shape();
  const TopoDS_Shape cut   = BRepAlgoAPI_Cut(box, notch).Shape();
  const auto corner = [&s](const gp_Pnt& m) {
    return std::abs(m.Y() - 10.) < 1e-6 && std::abs(std::abs(m.X() - 30.) - s.rn) < 1e-6;
  };
  const TopoDS_Shape rounded = round_edges(cut, edges_at(cut, corner), s.r);
  if (rounded.IsNull()) {
    return rounded;
  }
  // The chamfer's plane y + z = 20 - c (a prism along x) and cone (radius
  // rn at z = 10 - c, widening by 1 per unit up).
  const double               zf = 10. - s.c;
  BRepBuilderAPI_MakePolygon triangle(gp_Pnt(-1., 10.1, zf - 0.1), gp_Pnt(-1., 10.1, 10.1),
                                      gp_Pnt(-1., zf - 0.1, 10.1), true);
  const TopoDS_Shape         wedge =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(triangle.Wire()).Face(), gp_Vec(62., 0., 0.)).Shape();
  const TopoDS_Shape cone =
    BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(30., 10., zf - 0.1), gp::DZ()), s.rn - 0.1, s.rn + s.c + 0.1, s.c + 0.2)
      .Shape();
  return BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(rounded, wedge).Shape(), cone).Shape();
}

// The chamfer's foot: the side's edges with the plane (those of x past
// from_x) and the notch wall's edge with the cone.
std::vector<TopoDS_Edge> foot(const TopoDS_Shape& shape, const Size& s, bool side, bool notch, double from_x) {
  const double zf = 10. - s.c;
  return edges_at(shape, [&](const gp_Pnt& m) {
    const bool on_side  = std::abs(m.Y() - 10.) < 1e-6 && std::abs(m.Z() - zf) < 1e-6 && m.X() > from_x;
    const bool on_notch = std::abs(m.Z() - zf) < 1e-6 && std::abs(m.Y() - (10. - s.rn)) < 1e-6;
    return (side && on_side) || (notch && on_notch);
  });
}

// The faces of a shape lying on the sphere (centre, radius) within tol at
// every sample: their number and area.
double area_on_ball(const TopoDS_Shape& shape, const gp_Pnt& centre, double radius, double tol, int& count) {
  double area = 0.;
  count       = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    double            u0 = 0., u1 = 0., v0 = 0., v1 = 0.;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface s(face);
    double                    worst = 0.;
    for (int i = 0; i <= 6; ++i) {
      for (int j = 0; j <= 6; ++j) {
        const gp_Pnt p = s.Value(u0 + (u1 - u0) * i / 6., v0 + (v1 - v0) * j / 6.);
        worst          = std::max(worst, std::abs(p.Distance(centre) - radius));
      }
    }
    if (worst <= tol) {
      ++count;
      area += face_area(face);
    }
  }
  return area;
}

// The highest vertex of the faces of a shape on the cylinder of radius r
// about the vertical line through (x, y).
double top_of_cylinder(const TopoDS_Shape& shape, double x, double y, double r) {
  double top = -1e9;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface s(TopoDS::Face(f.Current()));
    if (s.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder k = s.Cylinder();
    if (std::abs(k.Radius() - r) > 1e-7 || !k.Axis().Direction().IsParallel(gp::DZ(), 1e-9)
        || std::hypot(k.Location().X() - x, k.Location().Y() - y) > 1e-7) {
      continue;
    }
    for (TopExp_Explorer v(f.Current(), TopAbs_VERTEX); v.More(); v.Next()) {
      top = std::max(top, BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Z());
    }
  }
  return top;
}

// The rolling on the side sign of the notch: the ball of r touching P
// (y + z = 20 - c) and the notch's wall (radius rn about x = 30, y = 10),
// its centre at the angle psi below the side's line seen from the notch's
// axis, from O's (psi_o) to the notch's bottom (pi / 2).
struct Rolling {
  Size   s;
  double sign;
  double rho;   // the centres' distance from the notch's axis
  double psi_o; // O's angle

  Rolling(const Size& size, double side)
      : s(size), sign(side), rho(size.rn + size.r), psi_o(std::asin(size.r / (size.rn + size.r))) {}

  gp_Pnt centre(double psi) const {
    const double y = 10. - rho * std::sin(psi);
    return gp_Pnt(30. + sign * rho * std::cos(psi), y, 20. - s.c - s.r * std::sqrt(2.) - y);
  }

  // The contact with P.
  gp_Pnt on_plane(double psi) const {
    return centre(psi).Translated(gp_Vec(0., 1., 1.) * (s.r / std::sqrt(2.)));
  }

  // The distance from p to the centres' curve, less r.
  double off(const gp_Pnt& p) const {
    const int n    = 400;
    double    best = 1e9, at = psi_o;
    for (int i = 0; i <= n; ++i) {
      const double psi = psi_o + (0.5 * test::kPi - psi_o) * i / n;
      const double d   = p.Distance(centre(psi));
      if (d < best) {
        best = d;
        at   = psi;
      }
    }
    const double step = (0.5 * test::kPi - psi_o) / n;
    double       lo = std::max(psi_o, at - step), hi = std::min(0.5 * test::kPi, at + step);
    for (int i = 0; i < 100; ++i) {
      const double a = lo + (hi - lo) / 3., b = hi - (hi - lo) / 3.;
      if (p.Distance(centre(a)) < p.Distance(centre(b))) {
        hi = b;
      } else {
        lo = a;
      }
    }
    return std::min(best, p.Distance(centre(0.5 * (lo + hi)))) - s.r;
  }

  // M: where the contact with P reaches the cone (the mitre).
  gp_Pnt mitre_end() const {
    const auto beyond = [&](double psi) {
      const gp_Pnt p = on_plane(psi);
      return std::hypot(p.X() - 30., p.Y() - 10.) - (s.rn + p.Z() - (10. - s.c));
    };
    double lo = psi_o, hi = 0.5 * test::kPi;
    for (int i = 0; i < 200; ++i) {
      const double m = 0.5 * (lo + hi);
      (beyond(m) > 0. ? lo : hi) = m;
    }
    return on_plane(0.5 * (lo + hi));
  }

  // Qt: where the notch chain's contact with the cone, run on past its
  // section through O, leaves the rolling.
  gp_Pnt torus_end() const {
    const double zo  = 10. - s.c + s.r * (1. - std::sqrt(2.));
    const double rq  = rho - s.r / std::sqrt(2.);
    const auto   at  = [&](double psi) {
      return gp_Pnt(30. + sign * rq * std::cos(psi), 10. - rq * std::sin(psi), zo + s.r / std::sqrt(2.));
    };
    double lo = psi_o - 1., hi = psi_o;
    for (int i = 0; i < 200; ++i) {
      const double m = 0.5 * (lo + hi);
      (off(at(m)) < 0. ? hi : lo) = m;
    }
    return at(0.5 * (lo + hi));
  }
};

bool has_vertex_at(const TopoDS_Shape& shape, const gp_Pnt& p, double tol) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) <= tol) {
      return true;
    }
  }
  return false;
}

// The unit normal of a face's surface at the point nearest to p.
gp_Vec normal_near(const TopoDS_Face& face, const gp_Pnt& p) {
  const occ::handle<Geom_Surface> s = BRep_Tool::Surface(face);
  GeomAPI_ProjectPointOnSurf      projection(p, s);
  double                          u = 0., v = 0.;
  projection.LowerDistanceParameters(u, v);
  gp_Pnt q;
  gp_Vec du, dv;
  s->D1(u, v, q, du, dv);
  const gp_Vec n = du.Crossed(dv);
  return n.Magnitude() > 1e-12 ? n.Normalized() : n;
}

// Whether a face lies on the sphere (centre, radius) at its middle and at
// a corner of its parameters.
bool on_ball(const TopoDS_Face& f, const gp_Pnt& centre, double radius) {
  const BRepAdaptor_Surface s(f);
  double                    u0 = 0., u1 = 0., v0 = 0., v1 = 0.;
  BRepTools::UVBounds(f, u0, u1, v0, v1);
  return std::abs(s.Value(0.5 * (u0 + u1), 0.5 * (v0 + v1)).Distance(centre) - radius) <= 1e-4
         && std::abs(s.Value(u0, v0).Distance(centre) - radius) <= 1e-4;
}

// The patch's edges with the face on the sphere and with the notch chain's
// torus, and the largest angle (degrees) between the two faces' normals at
// tenths along those with the sphere: the rolling goes on from the ball,
// tangent to it all along (the torus meets the rolling at an angle, save
// at the notch's wall).
struct Tangency {
  int    ball_edges  = 0;
  double ball        = 0.;
  int    torus_edges = 0;
};

void patch_tangency(const TopoDS_Shape& shape, const gp_Pnt& centre, double radius, Tangency& t) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> map;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, map);
  const auto is_patch = [&](const TopoDS_Face& f) {
    return BRepAdaptor_Surface(f).GetType() == GeomAbs_BSplineSurface && !on_ball(f, centre, radius);
  };
  const auto is_torus = [](const TopoDS_Face& f) { return BRepAdaptor_Surface(f).GetType() == GeomAbs_Torus; };
  for (int i = 1; i <= map.Extent(); ++i) {
    const NCollection_List<TopoDS_Shape>& faces = map(i);
    if (faces.Extent() != 2) {
      continue;
    }
    TopoDS_Face a = TopoDS::Face(faces.First());
    TopoDS_Face b = TopoDS::Face(faces.Last());
    if (is_patch(a)) {
      std::swap(a, b);
    }
    if (!is_patch(b) || !(on_ball(a, centre, radius) || is_torus(a))) {
      continue;
    }
    // (At this corner: the edge with the sphere on the ball, the one with
    // the torus from the ball's contact with the notch's wall.)
    const BRepAdaptor_Curve c(TopoDS::Edge(map.FindKey(i)));
    const gp_Pnt            m = c.Value(0.5 * (c.FirstParameter() + c.LastParameter()));
    const double            e = std::min(std::abs(c.Value(c.FirstParameter()).Distance(centre) - radius),
                              std::abs(c.Value(c.LastParameter()).Distance(centre) - radius));
    if (is_torus(a) ? (e > 1e-4 || m.Distance(centre) > 2. * radius) : std::abs(m.Distance(centre) - radius) > 1e-4) {
      continue;
    }
    if (is_torus(a)) {
      ++t.torus_edges;
      continue;
    }
    ++t.ball_edges;
    for (int k = 1; k < 10; ++k) {
      const gp_Pnt p     = c.Value(c.FirstParameter() + (c.LastParameter() - c.FirstParameter()) * k / 10.);
      const double cosab = std::abs(normal_near(a, p).Dot(normal_near(b, p)));
      t.ball             = std::max(t.ball, std::acos(std::min(1., cosab)) * 180. / test::kPi);
    }
  }
}

// The corner's patch (the face not on the sphere with a vertex at M): the
// largest distance of its points from the rolling (an 8 x 8 grid of its
// parameters, the points inside it, and tenths along its edges); the
// number of such faces.
double patch_off_rolling(const TopoDS_Shape& shape, const gp_Pnt& centre, const Rolling& rolling, int& count) {
  const gp_Pnt m     = rolling.mitre_end();
  double       worst = 0.;
  count              = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_BSplineSurface || on_ball(face, centre, rolling.s.r)
        || !has_vertex_at(face, m, 1e-4)) {
      continue;
    }
    ++count;
    double u0 = 0., u1 = 0., v0 = 0., v1 = 0.;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface s(face);
    for (int i = 0; i <= 8; ++i) {
      for (int j = 0; j <= 8; ++j) {
        const gp_Pnt2d          uv(u0 + (u1 - u0) * i / 8., v0 + (v1 - v0) * j / 8.);
        BRepClass_FaceClassifier inside(face, uv, 1e-7);
        if (inside.State() == TopAbs_IN) {
          worst = std::max(worst, std::abs(rolling.off(s.Value(uv.X(), uv.Y()))));
        }
      }
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve c(TopoDS::Edge(e.Current()));
      for (int k = 0; k <= 10; ++k) {
        const gp_Pnt p = c.Value(c.FirstParameter() + (c.LastParameter() - c.FirstParameter()) * k / 10.);
        worst          = std::max(worst, std::abs(rolling.off(p)));
      }
    }
  }
  return worst;
}

void test_two_roundings_meeting_on_one_ball() {
  for (const Size s : {Size{2., 2., 1.9}}) {
    const TopoDS_Shape shape = bar(s);
    CHECK(!shape.IsNull() && BRepCheck_Analyzer(shape).IsValid());
    if (shape.IsNull()) {
      return;
    }
    // The ball's centre at the notch's corner on each side.
    const double xy = std::sqrt((s.rn + s.r) * (s.rn + s.r) - s.r * s.r);
    const double zo     = 10. - s.c + s.r * (1. - std::sqrt(2.));
    const double volume = port::volume_of(shape);
    // The side rounded alone, once for all the cases below: both its edges
    // (for the corner toward -x), and the one past the notch.
    const TopoDS_Shape side_alone[2] = {round_edges(shape, foot(shape, s, true, false, -1.), s.r),
                                        round_edges(shape, foot(shape, s, true, false, 30. + s.rn + s.r), s.r)};
    for (const bool both : {false, true}) {
      const std::vector<double> signs = both ? std::vector<double>{-1., 1.} : std::vector<double>{1.};
      std::vector<TopoDS_Edge>  edges = foot(shape, s, true, true, both ? -1. : 30. + s.rn + s.r);
      CHECK(edges.size() == (both ? 3u : 2u));
      double first_change = 0.;
      for (const bool reversed : {false, true}) {
        if (reversed) {
          std::reverse(edges.begin(), edges.end());
        }
        std::printf("radius %g, notch %g, chamfer %g, %s, %s order\n",
                    s.r,
                    s.rn,
                    s.c,
                    both ? "both corners" : "one corner",
                    reversed ? "reversed" : "given");
        const TopoDS_Shape result = round_edges(shape, edges, s.r);
        CHECK(!result.IsNull());
        if (result.IsNull()) {
          continue;
        }
        CHECK(BRepCheck_Analyzer(result).IsValid());
        CHECK(closed(result));
        const double change = port::volume_of(result) - volume;
        std::printf("  the change of volume %.6f mm3\n", change);
        CHECK(change < 0.);
        if (reversed) {
          CHECK_NEAR_TOL(change, first_change, 1e-6);
        } else {
          first_change = change;
        }
        Tangency tangency;
        for (const double sign : signs) {
          const gp_Pnt o(30. + sign * xy, 10. - s.r, zo);
          // The side's piece over Y when the side is rounded alone.
          const TopoDS_Shape& alone   = side_alone[sign > 0. ? 1 : 0];
          int                 n_alone = 0, n_ball = 0;
          const double a_alone = alone.IsNull() ? 0. : area_on_ball(alone, o, s.r, 1e-4, n_alone);
          const double a_ball  = area_on_ball(result, o, s.r, 1e-4, n_ball);
          std::printf("  corner x %.4f: %d face(s) on the ball, %.6f mm2; the side's alone %.6f mm2\n",
                      o.X(),
                      n_ball,
                      a_ball,
                      a_alone);
          CHECK(n_ball == 1);
          CHECK(n_alone == 1);
          CHECK_NEAR_TOL(a_ball, a_alone, 1e-4);
          // Y ends at the ball's equator.
          const double y_top = top_of_cylinder(result, o.X(), o.Y(), s.r);
          std::printf("  the corner's cylinder up to z %.6f, the ball's centre at %.6f\n", y_top, zo);
          CHECK(std::abs(y_top - zo) <= 1e-5);
          // The mitre's end: where the rolling's contact with P reaches
          // it; the torus's end on C: where its contact leaves the rolling.
          const Rolling rolling(s, sign);
          const gp_Pnt  m  = rolling.mitre_end();
          const gp_Pnt  qt = rolling.torus_end();
          std::printf("  the mitre's end expected at (%.5f %.5f %.5f), the torus's at (%.5f %.5f %.5f)\n",
                      m.X(),
                      m.Y(),
                      m.Z(),
                      qt.X(),
                      qt.Y(),
                      qt.Z());
          CHECK(has_vertex_at(result, m, 1e-4));
          CHECK(has_vertex_at(result, qt, 1e-4));
          // The patch on the rolling, tangent to the sphere.
          int          n_patch = 0;
          const double off     = patch_off_rolling(result, o, rolling, n_patch);
          std::printf("  %d patch(es) at the corner, within %.6f of the rolling\n", n_patch, off);
          CHECK(n_patch == 1);
          CHECK(off <= 2e-4);
          patch_tangency(result, o, s.r, tangency);
        }
        std::printf("  the patch: %d edge(s) with the ball, normals within %.4f degrees; %d with the torus\n",
                    tangency.ball_edges,
                    tangency.ball,
                    tangency.torus_edges);
        CHECK(tangency.ball_edges == static_cast<int>(signs.size()));
        CHECK(tangency.torus_edges == static_cast<int>(signs.size()));
        CHECK(tangency.ball <= 0.5);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("4585", test_two_roundings_meeting_on_one_ball);
