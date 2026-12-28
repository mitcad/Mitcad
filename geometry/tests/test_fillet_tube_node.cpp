// SPDX-License-Identifier: MIT
// Roundings of the valleys where tubes meet, run on through the nodes where
// three of them meet a facet narrower than the radius (mitcad#1205).
//
// A frame of tubes of radius 19.5 (bores of 17.5) along four edges of
// tetrahedra from one point O, cut by a side plane: at each of two nodes
// three tubes meet, and a rod of radius 2.5 along the node's axis, capped
// square to it just past where the three tubes' surfaces meet, leaves a
// facet of about 5 mm² between them. The valleys where the tubes meet run
// from the facets' vertices to the side plane (one from node to node).
// Rounded with 3, wider than the facet: OCCT's corners at the facet's
// vertices fail. MitCad builds each valley's rounding, run on through the
// node, and joins them to the body: where they overlap at the node each
// keeps what lies outside the others, so the three meet at a point of the
// node's axis and the facet is buried (node_dressup.hpp). The stored
// design behind it has two such nodes. At a tangency weight other than 1
// (mitcad#5074) each valley's rounding is re-cut with the conic.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/blend.hpp"
#include "../src/node_dressup.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTube = 19.5;  // the tubes' radius
constexpr double kBore = 17.5;  // their bores'
constexpr double kRod = 2.5;    // the rods' along the nodes' axes
constexpr double kCap = 35.17;  // the rods' caps from O along the axes
constexpr double kSide = 4.0;   // the side plane from O along its normal
constexpr double kR = 3.0;      // the rounding's radius
constexpr double kPi = 3.14159265358979323846;

const gp_Dir kC(-1.0, 0.0, 0.0);
const gp_Dir kB(-0.5, std::sqrt(3.0) / 2.0, 0.0);
const gp_Dir kA(-0.5, std::sqrt(3.0) / 6.0, -std::sqrt(2.0 / 3.0));
const gp_Dir kA2(-0.5, std::sqrt(3.0) / 6.0, std::sqrt(2.0 / 3.0)); // kA mirrored in z = 0
const gp_Dir kSideNormal(-std::sqrt(3.0) / 2.0, 0.5, 0.0);           // between kB and kC

// A node's axis: halfway between its three tubes.
gp_Dir axis_of(const gp_Dir& a, const gp_Dir& b, const gp_Dir& c) {
  return gp_Dir(gp_Vec(a) + gp_Vec(b) + gp_Vec(c));
}

// A cylinder along `d` from O, its seam on the side away from the other
// tubes (off the valleys).
TopoDS_Shape cylinder(const gp_Dir& d, double radius, double from, double to) {
  gp_Vec away(0.0, 0.0, 0.0);
  for (const gp_Dir& other : {kA, kA2, kB, kC}) {
    if (!other.IsEqual(d, 1e-9)) {
      away -= gp_Vec(other);
    }
  }
  away -= gp_Vec(d) * away.Dot(gp_Vec(d));
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp::Origin().Translated(gp_Vec(d) * from), d, gp_Dir(away)), radius,
                                  to - from)
      .Shape();
}

TopoDS_Shape body() {
  TopoDS_Shape outer = cylinder(kC, kTube, -25.0, 70.0);
  TopoDS_Shape bores = cylinder(kC, kBore, -26.0, 71.0);
  for (const gp_Dir& d : {kB, kA, kA2}) {
    outer = BRepAlgoAPI_Fuse(outer, cylinder(d, kTube, -25.0, 70.0)).Shape();
    bores = BRepAlgoAPI_Fuse(bores, cylinder(d, kBore, -26.0, 71.0)).Shape();
  }
  TopoDS_Shape frame = BRepAlgoAPI_Cut(outer, bores).Shape();
  frame = BRepAlgoAPI_Fuse(frame, cylinder(axis_of(kA, kB, kC), kRod, 0.0, kCap)).Shape();
  frame = BRepAlgoAPI_Fuse(frame, cylinder(axis_of(kA2, kB, kC), kRod, 0.0, kCap)).Shape();
  // The side: the half towards the tubes beyond a plane across them.
  const gp_Ax2 side(gp::Origin().Translated(gp_Vec(kSideNormal) * kSide), kSideNormal);
  const gp_Pnt corner = side.Location().Translated(gp_Vec(side.XDirection()) * -200.0 +
                                                   gp_Vec(side.YDirection()) * -200.0);
  const TopoDS_Shape half =
      BRepPrimAPI_MakeBox(gp_Ax2(corner, kSideNormal, side.XDirection()), 400.0, 400.0, 200.0).Shape();
  return BRepAlgoAPI_Common(frame, half).Shape();
}

// The centre of the ball rolling in the valley of the tubes along `a` and
// `b`: the ellipse in the plane through their bisector and their normal at
// R + r from both axes.
struct Valley {
  gp_Dir u, n;
  double along_u, along_n;
  gp_Pnt at(double t) const {
    return gp::Origin().Translated(gp_Vec(u) * (along_u * std::cos(t)) + gp_Vec(n) * (along_n * std::sin(t)));
  }
  // The distance of a point from the ellipse (by sampling, then refining).
  double distance(const gp_Pnt& p) const {
    double best = 1e300;
    double at_best = 0.0;
    const int n_samples = 3600;
    for (int i = 0; i < n_samples; ++i) {
      const double t = 2.0 * kPi * i / n_samples;
      const double d = p.Distance(at(t));
      if (d < best) {
        best = d;
        at_best = t;
      }
    }
    double lo = at_best - 2.0 * kPi / n_samples;
    double hi = at_best + 2.0 * kPi / n_samples;
    for (int k = 0; k < 100; ++k) {
      const double m1 = lo + (hi - lo) / 3.0;
      const double m2 = hi - (hi - lo) / 3.0;
      if (p.Distance(at(m1)) < p.Distance(at(m2))) {
        hi = m2;
      } else {
        lo = m1;
      }
    }
    return p.Distance(at(0.5 * (lo + hi)));
  }
};

Valley valley_of(const gp_Dir& a, const gp_Dir& b) {
  Valley v;
  v.u = gp_Dir(gp_Vec(a) + gp_Vec(b));
  v.n = gp_Dir(gp_Vec(a).Crossed(gp_Vec(b)));
  const double half = std::acos(v.u.Dot(a)); // half the angle between them
  v.along_u = (kTube + kR) / std::sin(half);
  v.along_n = kTube + kR;
  return v;
}

// Where the roundings of a node's valleys meet its axis `s`: the point of
// the axis a radius from the ball's centre in the valley of `a` and `b`.
gp_Pnt meeting(const gp_Dir& s, const gp_Dir& a, const gp_Dir& b) {
  const Valley v = valley_of(a, b);
  double lo = kCap - 2.0;
  double hi = kCap + 2.0;
  for (int k = 0; k < 80; ++k) {
    const double m = 0.5 * (lo + hi);
    if (v.distance(gp::Origin().Translated(gp_Vec(s) * m)) > kR) {
      lo = m;
    } else {
      hi = m;
    }
  }
  return gp::Origin().Translated(gp_Vec(s) * (0.5 * (lo + hi)));
}

bool is_tube(const TopoDS_Face& face) {
  const BRepAdaptor_Surface s(face, false);
  return s.GetType() == GeomAbs_Cylinder && std::abs(s.Cylinder().Radius() - kTube) < 1e-9;
}

// The valleys: the names of the edges between two tubes with an end on a
// facet.
std::vector<std::string> valley_edges(const Shape& named) {
  const std::vector<gp_Dir> axes = {axis_of(kA, kB, kC), axis_of(kA2, kB, kC)};
  const auto on_a_facet = [&](const gp_Pnt& p) {
    for (const gp_Dir& s : axes) {
      if (std::abs(gp_Vec(gp::Origin(), p).Dot(gp_Vec(s)) - kCap) < 1e-6) {
        return true;
      }
    }
    return false;
  };
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(named.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<std::string> names;
  for (int i = 0; i < named.edge_count(); ++i) {
    const TopoDS_Edge& edge = named.edge(i);
    const NCollection_List<TopoDS_Shape>& faces = faces_of.FindFromKey(edge);
    bool tubes = faces.Extent() == 2 && !faces.First().IsSame(faces.Last());
    for (const TopoDS_Shape& f : faces) {
      tubes = tubes && is_tube(TopoDS::Face(f));
    }
    TopoDS_Vertex v0;
    TopoDS_Vertex v1;
    TopExp::Vertices(edge, v0, v1);
    if (tubes && (on_a_facet(BRep_Tool::Pnt(v0)) || on_a_facet(BRep_Tool::Pnt(v1)))) {
      names.push_back(named.edge_name(i));
    }
  }
  return names;
}

// How far a face lies off the nearest valley's pipe of radius r about its
// ball's centre, at most, at 25 points inside its parameters.
double off_the_pipes(const TopoDS_Face& face) {
  const std::vector<Valley> valleys = {valley_of(kA, kB), valley_of(kA, kC), valley_of(kB, kC), valley_of(kA2, kB),
                                       valley_of(kA2, kC)};
  const BRepAdaptor_Surface s(face);
  double best_valley = 1e300;
  for (const Valley& v : valleys) {
    double off = 0.0;
    for (int i = 1; i < 6; ++i) {
      for (int j = 1; j < 6; ++j) {
        const gp_Pnt p = s.Value(s.FirstUParameter() + (s.LastUParameter() - s.FirstUParameter()) * i / 6.0,
                                 s.FirstVParameter() + (s.LastVParameter() - s.FirstVParameter()) * j / 6.0);
        off = std::max(off, std::abs(v.distance(p) - kR));
      }
    }
    best_valley = std::min(best_valley, off);
  }
  return best_valley;
}

// The least cosine between the normal of a rounding's surface along its two
// sides (its contacts) and the normal there of the tube it touches: the
// tube whose surface the point lies on.
double tangent_to_a_tube(const Geom_BSplineSurface& surface) {
  double least = 1.0;
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  surface.Bounds(u0, u1, v0, v1);
  for (const double u : {u0, u1}) {
    for (int i = 0; i <= 20; ++i) {
      gp_Pnt p;
      gp_Vec du;
      gp_Vec dv;
      surface.D1(u, v0 + (v1 - v0) * i / 20.0, p, du, dv);
      double best = 1e300;
      double cosine = 0.0;
      for (const gp_Dir& axis : {kA, kA2, kB, kC}) {
        const gp_Vec from(gp::Origin(), p);
        const gp_Vec radial = from - gp_Vec(axis) * from.Dot(gp_Vec(axis));
        const double off = std::abs(radial.Magnitude() - kTube);
        // (Where two tubes cross, the one it is tangent to.)
        const double c = std::abs(du.Crossed(dv).Normalized().Dot(radial.Normalized()));
        if (off < best - 1e-5 || (off < best + 1e-5 && c > cosine)) {
          best = std::min(best, off);
          cosine = c;
        }
      }
      least = std::min(least, best < 1e-4 ? cosine : 0.0);
    }
  }
  return least;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The frame of tubes and its valleys' edges.
struct Frame {
  ShapePtr named;
  std::vector<std::string> valleys;
};

const Frame& frame() {
  static const Frame made = [] {
    Frame out;
    out.named = import_body(body(), "F1", 1);
    out.valleys = valley_edges(*out.named);
    return out;
  }();
  return made;
}

// The frame's valleys rounded with the rolling ball, made once for the two
// tests that read it.
const ShapePtr& ball_rounded() {
  static const ShapePtr made = fillet("F2", *frame().named, frame().valleys, kR);
  return made;
}

void test_valleys_rounded_through_the_nodes() {
  const ShapePtr& named = frame().named;
  CHECK(BRepCheck_Analyzer(named->occt()).IsValid());
  const std::vector<gp_Dir> axes = {axis_of(kA, kB, kC), axis_of(kA2, kB, kC)};
  const std::vector<std::string>& names = frame().valleys;
  // (The booleans split the valley from node to node at its middle, where
  // it crosses the plane of its tubes' axes: two edges, one rounding.)
  CHECK(names.size() == 6);
  if (names.size() != 6) {
    return;
  }
  const ShapePtr& rounded = ball_rounded();
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  // Each valley's rounding: one face, on the pipe of radius r about its
  // ball's centre (OCCT's rounding of the two tubes, approximated).
  double worst = 0.0;
  for (const std::string& edge : names) {
    int count = 0;
    for (int f = 0; f < rounded->face_count(); ++f) {
      bool mine = false;
      for (const std::string& name : rounded->face_names(f)) {
        mine = mine || name == "F2:fillet(" + edge + ")";
      }
      if (!mine) {
        continue;
      }
      ++count;
      worst = std::max(worst, off_the_pipes(rounded->face(f)));
    }
    CHECK(count == 1);
  }
  std::printf("roundings off their pipes by at most %.3g mm\n", worst);
  CHECK(worst < 1e-5);
  // The facets are gone: no plane square to a node's axis is left.
  for (int f = 0; f < rounded->face_count(); ++f) {
    const BRepAdaptor_Surface s(rounded->face(f), false);
    if (s.GetType() != GeomAbs_Plane) {
      continue;
    }
    for (const gp_Dir& axis : axes) {
      CHECK(!s.Plane().Axis().Direction().IsParallel(axis, 1e-6));
    }
  }
  // At each node the three roundings meet at a point of its axis.
  for (const auto& [s, a] : {std::pair<gp_Dir, gp_Dir>{axes[0], kA}, std::pair<gp_Dir, gp_Dir>{axes[1], kA2}}) {
    const gp_Pnt expected = meeting(s, a, kB);
    double nearest = 1e300;
    for (TopExp_Explorer v(rounded->occt(), TopAbs_VERTEX); v.More(); v.Next()) {
      nearest = std::min(nearest, BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(expected));
    }
    std::printf("node vertex %.3g mm from the meeting point on the axis\n", nearest);
    CHECK(nearest < 1e-5);
  }
}

// The same valleys rounded at tangency weight 2 (mitcad#5074): the
// kernel's rolling ball fails at the nodes as above, and so does the
// chamfer at the contact distance that a weighted rounding is built on.
// Each valley's rounding is the one above, run on through the node, re-cut
// with the conic through the ball's contact points (its middle weight
// twice the arc's, fuller towards the valley's corner): one face for each
// valley, off the ball's pipe now, and less material added than the
// rolling ball's.
void test_weighted_valleys_rounded_through_the_nodes() {
  const ShapePtr& named = frame().named;
  const std::vector<std::string>& names = frame().valleys;
  CHECK(names.size() == 6);
  if (names.size() != 6) {
    return;
  }
  FilletSet set;
  set.edges = names;
  set.size = FilletSize::Constant;
  set.radius = kR;
  set.weight = 2.0;
  set.tangent_chain = true;
  ShapePtr weighted;
  try {
    weighted = fillet("F2", *named, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the weighted valleys through the nodes failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(BRepCheck_Analyzer(weighted->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(weighted->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  double nearest = 1e300;
  for (const std::string& edge : names) {
    int count = 0;
    for (int f = 0; f < weighted->face_count(); ++f) {
      bool mine = false;
      for (const std::string& name : weighted->face_names(f)) {
        mine = mine || name == "F2:fillet(" + edge + ")";
      }
      if (mine) {
        ++count;
        nearest = std::min(nearest, off_the_pipes(weighted->face(f)));
      }
    }
    CHECK(count == 1);
  }
  std::printf("weighted roundings off the pipes by at least %.3g mm\n", nearest);
  CHECK(nearest > 1e-2 && nearest < kR);
  const ShapePtr& round = ball_rounded();
  const double before = volume_of(named->occt());
  const double added = volume_of(weighted->occt()) - before;
  const double added_round = volume_of(round->occt()) - before;
  std::printf("the weighted valleys add %.3f mm3, the rolling ball's %.3f mm3\n", added, added_round);
  CHECK(added > 0.0 && added < added_round);
}

// One valley's conic re-cut as the construction through the nodes makes it
// (mitcad#6082; conic_rounding in node_dressup.cpp): the two tubes as rods,
// cut by the side plane at one end and square to the valley a little past
// the node at the other, the kernel's rolling ball of radius 2 along the
// valley, and reweight_blends over the walk's own knots at weight 2 (the
// reported design's valleys). The surface is the conic itself across
// (degree 2, 3 poles) and tangent to both tubes: a Gordon surface through
// the same curves had 7 x 699 poles, and every boolean on it took seconds.
void test_a_valleys_conic_over_its_walks_knots() {
  constexpr double kRadius = 2.0;
  const Valley ball = valley_of(kA, kB);
  // The valley itself: the ellipse the two tubes cross in.
  const double along_u = kTube / std::sin(std::acos(ball.u.Dot(kA)));
  const auto at = [&](double t) {
    return gp::Origin().Translated(gp_Vec(ball.u) * (along_u * std::cos(t)) + gp_Vec(ball.n) * (kTube * std::sin(t)));
  };
  // Where the valley ends at the node (it crosses the node's axis there),
  // and the way out of it.
  constexpr double kNode = -0.6155;
  const gp_Dir out(gp_Vec(ball.u) * (along_u * std::sin(kNode)) - gp_Vec(ball.n) * (kTube * std::cos(kNode)));
  TopoDS_Shape rods = BRepAlgoAPI_Fuse(cylinder(kA, kTube, -100.0, 100.0), cylinder(kB, kTube, -100.0, 100.0)).Shape();
  const std::vector<gp_Ax2> ends = {
      gp_Ax2(gp::Origin().Translated(gp_Vec(kSideNormal) * kSide), kSideNormal.Reversed()),
      gp_Ax2(at(kNode).Translated(gp_Vec(out) * (3.0 * kRadius)), out)};
  for (const gp_Ax2& end : ends) {
    // (The half past the end's plane.)
    const gp_Pnt corner =
        end.Location().Translated(gp_Vec(end.XDirection()) * -400.0 + gp_Vec(end.YDirection()) * -400.0);
    const TopoDS_Shape past =
        BRepPrimAPI_MakeBox(gp_Ax2(corner, end.Direction(), end.XDirection()), 800.0, 800.0, 400.0).Shape();
    rods = BRepAlgoAPI_Cut(rods, past).Shape();
  }
  // The rods' edge along the valley.
  TopoDS_Edge along;
  for (TopExp_Explorer it(rods, TopAbs_EDGE); it.More() && along.IsNull(); it.Next()) {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(TopoDS::Edge(it.Current()), first, last);
    if (curve.IsNull()) {
      continue;
    }
    const GeomAPI_ProjectPointOnCurve foot(at(0.2), curve, first, last);
    if (foot.NbPoints() > 0 && foot.LowerDistance() < 1e-5) {
      along = TopoDS::Edge(it.Current());
    }
  }
  CHECK(!along.IsNull());
  if (along.IsNull()) {
    return;
  }
  BRepFilletAPI_MakeFillet rounding(rods);
  rounding.Add(kRadius, along);
  rounding.Build();
  CHECK(rounding.IsDone());
  if (!rounding.IsDone()) {
    return;
  }
  const auto named = [](const TopoDS_Shape& shape, const std::string& blend) {
    std::vector<Shape::NamedFace> faces;
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      const BRepAdaptor_Surface surface(face, false);
      std::string name = "N:end";
      if (surface.GetType() == GeomAbs_Cylinder) {
        name = surface.Cylinder().Axis().Direction().IsParallel(kA, 1e-3) ? "N:tube(0)" : "N:tube(1)";
      } else if (surface.GetType() != GeomAbs_Plane) {
        name = blend;
      }
      faces.push_back({face, NameList{name}});
    }
    return std::make_shared<Shape>(shape, faces);
  };
  const auto tubes = named(rods, "N:end");
  const std::string edge = tubes->edge_name(tubes->edge_index(along));
  CHECK(!edge.empty());
  const std::string blend = "N:fillet(" + edge + ")";
  const auto rolled = named(rounding.Shape(), blend);
  detail::BlendSection section;
  section.weight = 2.0;
  const ShapePtr recut = detail::reweight_blends("N", *tubes, *rolled, {{edge, section}}, nullptr, true);
  CHECK(BRepCheck_Analyzer(recut->occt()).IsValid());
  int count = 0;
  for (int f = 0; f < recut->face_count(); ++f) {
    const NameList& names = recut->face_names(f);
    if (std::find(names.begin(), names.end(), blend) == names.end()) {
      continue;
    }
    ++count;
    const occ::handle<Geom_BSplineSurface> conics =
        occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(recut->face(f)));
    CHECK(!conics.IsNull());
    if (conics.IsNull()) {
      continue;
    }
    std::printf("a valley's conic surface: %d x %d poles of degree %d x %d\n", conics->NbUPoles(), conics->NbVPoles(),
                conics->UDegree(), conics->VDegree());
    CHECK(conics->UDegree() == 2 && conics->NbUPoles() == 3);
    CHECK(conics->NbVPoles() <= 200);
    const double tangent = tangent_to_a_tube(*conics);
    std::printf("its normals at its contacts within %.3g rad of the tubes'\n", std::acos(std::min(1.0, tangent)));
    CHECK(tangent > std::cos(1e-3));
  }
  CHECK(count == 1);
  // What the re-cut rounding adds to its rods (mitcad#6578): one solid of
  // the same volume wherever the valley lies. Turned about a slanted axis,
  // the operands are the same but for their last digits, which decided
  // whether the cut without a fuzzy value made no solid, one or two, and of
  // how much material.
  double first_volume = 0.0;
  for (int turn = 0; turn < 4; ++turn) {
    gp_Trsf placed;
    placed.SetRotation(gp_Ax1(gp_Pnt(3.0, -7.0, 11.0), gp_Dir(1.0, 2.0, 3.0)), 0.7 * turn);
    const TopoDS_Shape rolled_there = BRepBuilderAPI_Transform(recut->occt(), placed, true).Shape();
    const TopoDS_Shape rods_there = BRepBuilderAPI_Transform(rods, placed, true).Shape();
    const detail::RoundingLessRods cut = detail::rounding_less_rods(rolled_there, rods_there, true);
    CHECK(!cut.fill.IsNull());
    if (cut.fill.IsNull()) {
      continue;
    }
    int solids = 0;
    for (TopExp_Explorer it(cut.fill, TopAbs_SOLID); it.More(); it.Next()) {
      ++solids;
    }
    const double volume = volume_of(cut.fill);
    std::printf("turned by %.1f: the valley's fill is %d solids of %.4f mm3, cut with a fuzzy value of %.3g mm\n",
                0.7 * turn, solids, volume, cut.fuzzy);
    CHECK(solids == 1);
    CHECK(volume > 0.0);
    // (The first value of the cut, not one it came to by failing.)
    CHECK(cut.fuzzy > 0.0 && cut.fuzzy < 2.0e-5);
    if (turn == 0) {
      first_volume = volume;
    }
    CHECK(std::abs(volume - first_volume) < 0.02);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_tube_node) {
  test::guarded("test_valleys_rounded_through_the_nodes", test::test_valleys_rounded_through_the_nodes);
  test::guarded("test_weighted_valleys_rounded_through_the_nodes",
                test::test_weighted_valleys_rounded_through_the_nodes);
  test::guarded("test_a_valleys_conic_over_its_walks_knots", test::test_a_valleys_conic_over_its_walks_knots);
  if (test::failures == 0) {
    std::puts("test_fillet_tube_node: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
