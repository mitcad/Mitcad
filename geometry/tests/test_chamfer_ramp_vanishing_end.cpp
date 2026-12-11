// SPDX-License-Identifier: MIT
// A chamfer, Tangent Chain off, of the two side edges of a ramp where the
// ramp's face narrows to nothing (mitcad#4087, MitCad Cloud report #1463,
// its corner rebuilt in its own frame from the reported design's sketches).
//
// A block 4 to 14 high, a raised part 14 to 20 high on the y < 0 side, and
// a ramp rising from 14 at y = 22.3 to 20 at y = 0, where it meets the
// raised part's top. A notch is cut out of all three: its walls are the
// plane y = 0 (x > 0) and a plane leaning back at 107.47 degrees from it,
// joined by a rounding of radius 2 whose axis is the line x = 0, y = 2. The
// ramp's side edges are a line on the leaning wall (22.62 long, 14 to
// 19.62 high) and, running on from it tangentially, an ellipse on the
// rounding (19.62 to 20 high), which reaches the raised part's top at
// x = y = 0 tangent to the top's edge with the ramp and to the edge between
// the top and the wall y = 0: the ramp's face narrows to nothing there, and
// the edge between the top and that wall continues the ellipse smoothly.
// The geometry kernel ends the bevel of the two edges there and fails (no
// face at that vertex crosses the bevel).
//
// Chamfered 0.2 and 0.5 with Tangent Chain off: one valid solid with a
// bevel on each of the two edges and on no other, ending flat in the plane
// x = 0 (one face of its own there), the edge between the top and the wall
// y = 0 kept whole; the volume taken away equals the kernel's bevel of the
// two edges on the part of the block at x <= 0 (where the plane ends it).
//
// Each edge alone (mitcad#4156), 0.2 and 0.5, Tangent Chain off: the line
// runs on into the ellipse, which turns away from the material (the
// rounding is an inner corner of the walls), and the ellipse runs on back
// into the line and reaches the vertex where the ramp's face vanishes. One
// valid solid bevelled on that edge only, ending flat in the plane normal
// to the edge where it meets the other (and, the ellipse's, where the face
// vanishes): the volume taken away equals the kernel's bevel of that edge
// on the part of the block between those planes.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRep_Tool.hxx>
#include <TopExp.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::ChamferSet;
using mitcad::geometry::ChamferType;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kTop = 20.0;
constexpr double kFoot = 14.0;
constexpr double kRun = 22.30025869820755; // the ramp rises 6 over it
constexpr double kRound = 2.0;
// The leaning wall's direction from the rounding, away from the wall y = 0.
constexpr double kLeanX = -0.3001381069301511;
constexpr double kLeanY = 0.9538957578102469;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int solids_of(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The corner where the leaning wall meets the wall y = 0, before rounding.
double corner_x() {
  const double angle = std::acos(kLeanX);
  return -kRound / std::tan(0.5 * angle);
}

TopoDS_Shape prism(const std::vector<gp_Pnt>& points, const gp_Vec& along) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Pnt& p : points) {
    polygon.Add(p);
  }
  polygon.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(polygon.Wire()).Face(), along).Shape();
}

TopoDS_Shape ramp_body() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-40.0, -20.0, 4.0), 80.0, 60.0, 10.0).Shape();
  const TopoDS_Shape raised = BRepPrimAPI_MakeBox(gp_Pnt(-40.0, -20.0, kFoot), 80.0, 20.0, kTop - kFoot).Shape();
  const TopoDS_Shape ramp =
      prism({gp_Pnt(-25.0, 0.0, kFoot), gp_Pnt(-25.0, 0.0, kTop), gp_Pnt(-25.0, kRun, kFoot)}, gp_Vec(30.0, 0.0, 0.0));
  const double x0 = corner_x();
  // (Its third side runs far past the block, leaving no corner of the
  // block cut off as a solid of its own: the body is one solid.)
  const double side = 200.0;
  const TopoDS_Shape notch =
      prism({gp_Pnt(x0, 0.0, 0.0), gp_Pnt(x0 + side, 0.0, 0.0), gp_Pnt(x0 + side * kLeanX, side * kLeanY, 0.0)},
            gp_Vec(0.0, 0.0, 30.0));
  BRepFilletAPI_MakeFillet rounded(notch);
  for (TopExp_Explorer it(notch, TopAbs_EDGE); it.More(); it.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(it.Current()));
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    if (std::abs(a.X() - x0) < 1e-9 && std::abs(b.X() - x0) < 1e-9 && std::abs(a.Y()) < 1e-9 &&
        std::abs(b.Y()) < 1e-9 && rounded.Contour(TopoDS::Edge(it.Current())) == 0) {
      rounded.Add(kRound, TopoDS::Edge(it.Current()));
    }
  }
  rounded.Build();
  if (!rounded.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape joined =
      BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(block, raised).Shape(), ramp).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Cut(joined, rounded.Shape()).Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

// Whether a point lies on the ramp's plane.
bool on_ramp(const gp_Pnt& p) {
  return std::abs(p.Z() - (kTop - (kTop - kFoot) * p.Y() / kRun)) < 1e-6;
}

// The ramp's side edge on the rounding (`ellipse`) or on the leaning wall.
TopoDS_Edge side_edge(const TopoDS_Shape& shape, bool ellipse) {
  const double x0 = corner_x();
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(it.Current()));
    const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (!on_ramp(m) || m.Y() <= 1e-6) {
      continue;
    }
    const bool on_rounding = std::abs(std::hypot(m.X(), m.Y() - kRound) - kRound) < 1e-6;
    const double across = (m.X() - x0) * kLeanY - m.Y() * kLeanX; // from the leaning wall's plane
    if ((ellipse && on_rounding) || (!ellipse && std::abs(across) < 1e-6)) {
      return TopoDS::Edge(it.Current());
    }
  }
  return TopoDS_Edge();
}

// Faces of the shape with a name that starts with `prefix`.
int faces_named(const Shape& shape, const std::string& prefix) {
  int n = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, prefix.size(), prefix) == 0) {
        ++n;
        break;
      }
    }
  }
  return n;
}

// The kernel's bevel of the two edges on the part of the body at x <= 0,
// joined to the rest: the volume the chamfer should take away.
double taken_on_part(const TopoDS_Shape& body, double distance) {
  const TopoDS_Shape space = BRepPrimAPI_MakeBox(gp_Pnt(-100.0, -100.0, -100.0), 100.0, 200.0, 200.0).Shape();
  const TopoDS_Shape part = BRepAlgoAPI_Common(body, space).Shape();
  const TopoDS_Shape rest = BRepAlgoAPI_Cut(body, space).Shape();
  BRepFilletAPI_MakeChamfer bevel(part);
  for (const bool ellipse : {false, true}) {
    const TopoDS_Edge edge = side_edge(part, ellipse);
    if (edge.IsNull()) {
      return -1.0;
    }
    if (bevel.Contour(edge) == 0) {
      bevel.Add(distance, edge);
    }
  }
  bevel.Build();
  if (!bevel.IsDone()) {
    return -1.0;
  }
  const TopoDS_Shape made = BRepAlgoAPI_Fuse(bevel.Shape(), rest).Shape();
  return volume_of(body) - volume_of(made);
}

// The direction along `edge` out of it at its vertex `vertex`.
gp_Dir out_of(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  const BRepAdaptor_Curve curve(edge);
  const double u = BRep_Tool::Parameter(vertex, edge);
  gp_Pnt p;
  gp_Vec d1;
  curve.D1(u, p, d1);
  const bool at_last = std::abs(u - curve.LastParameter()) < std::abs(u - curve.FirstParameter());
  return gp_Dir(at_last ? d1 : -d1);
}

// `space` cut down to the side of the plane through the vertex normal to
// `out` that `out` points away from.
TopoDS_Shape before_plane(const TopoDS_Shape& space, const TopoDS_Vertex& vertex, const gp_Dir& out) {
  const gp_Pnt p = BRep_Tool::Pnt(vertex);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(gp_Pln(p, out)).Face();
  const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(face, p.Translated(-gp_Vec(out))).Solid();
  return BRepAlgoAPI_Common(space, half).Shape();
}

// The kernel's bevel of one edge (the ellipse or the line) on the part of
// the body between the planes normal to it at its ends where it meets the
// other edge and, the ellipse's, where the ramp's face vanishes, joined to
// the rest: the volume the chamfer of that edge alone should take away.
double taken_alone(const TopoDS_Shape& body, double distance, bool ellipse) {
  const TopoDS_Edge line = side_edge(body, false);
  const TopoDS_Edge arc = side_edge(body, true);
  TopoDS_Vertex joint;
  if (line.IsNull() || arc.IsNull() || !TopExp::CommonVertex(line, arc, joint)) {
    return -1.0;
  }
  const TopoDS_Edge& edge = ellipse ? arc : line;
  TopoDS_Shape space = BRepPrimAPI_MakeBox(gp_Pnt(-200.0, -200.0, -200.0), 400.0, 400.0, 400.0).Shape();
  space = before_plane(space, joint, out_of(edge, joint));
  if (ellipse) {
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(arc, first, last);
    const TopoDS_Vertex top = first.IsSame(joint) ? last : first;
    space = before_plane(space, top, out_of(arc, top));
  }
  const TopoDS_Shape inside = BRepAlgoAPI_Common(body, space).Shape();
  TopoDS_Shape made = BRepAlgoAPI_Cut(body, space).Shape();
  TopoDS_Shape part;
  std::vector<TopoDS_Shape> others;
  for (TopExp_Explorer it(inside, TopAbs_SOLID); it.More(); it.Next()) {
    if (part.IsNull() && !side_edge(it.Current(), ellipse).IsNull()) {
      part = it.Current();
    } else {
      others.push_back(it.Current());
    }
  }
  if (part.IsNull()) {
    return -1.0;
  }
  BRepFilletAPI_MakeChamfer bevel(part);
  bevel.Add(distance, side_edge(part, ellipse));
  bevel.Build();
  if (!bevel.IsDone()) {
    return -1.0;
  }
  made = BRepAlgoAPI_Fuse(made, bevel.Shape()).Shape();
  for (const TopoDS_Shape& other : others) {
    made = BRepAlgoAPI_Fuse(made, other).Shape();
  }
  return volume_of(body) - volume_of(made);
}

void test_two_edges_without_their_chain() {
  const TopoDS_Shape shape = ramp_body();
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  const ShapePtr body = import_body(shape, "F1", 0);
  CHECK(mitcad::geometry::detail::is_valid(body->occt()));
  CHECK(solids_of(body->occt()) == 1);
  const TopoDS_Edge line = side_edge(body->occt(), false);
  const TopoDS_Edge ellipse = side_edge(body->occt(), true);
  CHECK(!line.IsNull() && !ellipse.IsNull());
  if (line.IsNull() || ellipse.IsNull()) {
    return;
  }
  // (The reported edges' lengths.)
  const double line_length = GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(line));
  const double ellipse_length = GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(ellipse));
  std::fprintf(stderr, "line %.4f, ellipse %.4f long\n", line_length, ellipse_length);
  CHECK(std::abs(line_length - 22.6208) < 1e-3);
  CHECK(ellipse_length > 2.0 && ellipse_length < 3.0);
  const std::string line_name = body->edge_name(body->edge_index(line));
  const std::string ellipse_name = body->edge_name(body->edge_index(ellipse));
  CHECK(!line_name.empty() && !ellipse_name.empty());
  for (const double distance : {0.2, 0.5}) {
    ChamferSet set;
    set.edges = {line_name, ellipse_name};
    set.spec.type = ChamferType::EqualDistance;
    set.spec.distance = distance;
    set.tangent_chain = false;
    ShapePtr result;
    try {
      result = mitcad::geometry::chamfer("F4", *body, std::vector<ChamferSet>{set});
    } catch (const std::exception& error) {
      std::fprintf(stderr, "the chamfer of %.1f failed: %s\n", distance, error.what());
      CHECK(false);
      continue;
    }
    CHECK(mitcad::geometry::detail::is_valid(result->occt()));
    CHECK(solids_of(result->occt()) == 1);
    // A bevel on each of the two edges and on no other.
    const int on_line = faces_named(*result, "F4:chamfer(" + line_name + ")");
    const int on_ellipse = faces_named(*result, "F4:chamfer(" + ellipse_name + ")");
    const int ends = faces_named(*result, "F4:runout_end(");
    int others = 0;
    for (int f = 0; f < result->face_count(); ++f) {
      for (const std::string& name : result->face_names(f)) {
        if (name.compare(0, 11, "F4:chamfer(") == 0 && name.find(line_name) == std::string::npos &&
            name.find(ellipse_name) == std::string::npos) {
          std::fprintf(stderr, "a bevel of another edge: %s\n", name.c_str());
          ++others;
        }
      }
    }
    std::fprintf(stderr, "%.1f: %d faces of the line's bevel, %d of the ellipse's, %d flat ends\n", distance,
                 on_line, on_ellipse, ends);
    CHECK(on_line >= 1);
    CHECK(on_ellipse >= 1);
    CHECK(others == 0);
    CHECK(ends == 1);
    // The edge between the top and the wall y = 0 kept whole, sharp.
    bool kept = false;
    for (int e = 0; e < result->edge_count(); ++e) {
      const BRepAdaptor_Curve curve(result->edge(e));
      const gp_Pnt a = curve.Value(curve.FirstParameter());
      const gp_Pnt b = curve.Value(curve.LastParameter());
      kept = kept || (std::abs(a.Y()) < 1e-6 && std::abs(b.Y()) < 1e-6 && std::abs(a.Z() - kTop) < 1e-6 &&
                      std::abs(b.Z() - kTop) < 1e-6 && std::abs(std::abs(b.X() - a.X()) - 40.0) < 1e-6);
    }
    CHECK(kept);
    const double taken = volume_of(body->occt()) - volume_of(result->occt());
    const double want = taken_on_part(shape, distance);
    std::fprintf(stderr, "%.1f: taken %.6f, on the part %.6f\n", distance, taken, want);
    CHECK(want > 0.0);
    CHECK(std::abs(taken - want) <= 1e-5 * want + 1e-7);
  }
}

void test_each_edge_alone() {
  const TopoDS_Shape shape = ramp_body();
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  const ShapePtr body = import_body(shape, "F1", 0);
  const TopoDS_Edge line = side_edge(body->occt(), false);
  const TopoDS_Edge ellipse = side_edge(body->occt(), true);
  CHECK(!line.IsNull() && !ellipse.IsNull());
  if (line.IsNull() || ellipse.IsNull()) {
    return;
  }
  const std::string line_name = body->edge_name(body->edge_index(line));
  const std::string ellipse_name = body->edge_name(body->edge_index(ellipse));
  CHECK(!line_name.empty() && !ellipse_name.empty());
  for (const bool alone_ellipse : {false, true}) {
    const std::string& name = alone_ellipse ? ellipse_name : line_name;
    const std::string& other = alone_ellipse ? line_name : ellipse_name;
    const char* which = alone_ellipse ? "the ellipse" : "the line";
    for (const double distance : {0.2, 0.5}) {
      ChamferSet set;
      set.edges = {name};
      set.spec.type = ChamferType::EqualDistance;
      set.spec.distance = distance;
      set.tangent_chain = false;
      ShapePtr result;
      try {
        result = mitcad::geometry::chamfer("F4", *body, std::vector<ChamferSet>{set});
      } catch (const std::exception& error) {
        std::fprintf(stderr, "the chamfer of %s alone, %.1f, failed: %s\n", which, distance, error.what());
        CHECK(false);
        continue;
      }
      CHECK(mitcad::geometry::detail::is_valid(result->occt()));
      CHECK(solids_of(result->occt()) == 1);
      // A bevel on that edge and on no other; flat where it meets the
      // other edge, and the ellipse's where the ramp's face vanishes.
      const int own = faces_named(*result, "F4:chamfer(" + name + ")");
      const int on_other = faces_named(*result, "F4:chamfer(" + other + ")");
      const int ends = faces_named(*result, "F4:runout_end(");
      int others = 0;
      for (int f = 0; f < result->face_count(); ++f) {
        for (const std::string& face : result->face_names(f)) {
          if (face.compare(0, 11, "F4:chamfer(") == 0 && face.find(name) == std::string::npos) {
            std::fprintf(stderr, "a bevel of another edge: %s\n", face.c_str());
            ++others;
          }
        }
      }
      std::fprintf(stderr, "%s alone, %.1f: %d faces of its bevel, %d of the other's, %d flat ends\n", which,
                   distance, own, on_other, ends);
      CHECK(own >= 1);
      CHECK(on_other == 0);
      CHECK(others == 0);
      CHECK(ends == (alone_ellipse ? 2 : 1));
      const double taken = volume_of(body->occt()) - volume_of(result->occt());
      const double want = taken_alone(shape, distance, alone_ellipse);
      std::fprintf(stderr, "%s alone, %.1f: taken %.6f, on the part %.6f\n", which, distance, taken, want);
      CHECK(want > 0.0);
      CHECK(std::abs(taken - want) <= 1e-5 * want + 1e-7);
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_ramp_vanishing_end) {
  test::guarded("test_two_edges_without_their_chain", test::test_two_edges_without_their_chain);
  test::guarded("test_each_edge_alone", test::test_each_edge_alone);
  if (test::failures == 0) {
    std::puts("test_chamfer_ramp_vanishing_end: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
