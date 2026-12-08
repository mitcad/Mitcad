// SPDX-License-Identifier: MIT
// A chamfer with Tangent Chain off whose bevel is wider than the rounded
// corners its edge's chain runs on into (GitHub #1216, mitcad#3595).
//
// The reported design: a profile 41 wide and about 62 high, its top a long
// sloped straight side between a corner rounded with 3 (towards the right
// side) and an arc of radius 8 over the top, then a short straight stretch
// and another corner rounded with 3 down to the left side; extruded 15.
// The cap's edge along the long sloped side is chamfered with two
// distances, 16 along the cap (the Reference Face) and 8 down the side,
// Tangent Chain off, Corner Type Chamfer. The edge's chain runs on round the
// rounded corners, the straight sides and the arc: a bevel 16 wide fits
// round none of the corners rounded with 3, so the dressup over the whole
// chain, from which Tangent Chain off took the bevel's ends, failed, and
// the chamfer was refused ("the chamfer is wider than the face beside its
// edge and would take that face away, but cannot meet the faces beyond
// it"). The bevel is one plane, 16 in along the cap and 8 down the side,
// carried on past the edge's ends until it leaves the body through the
// rounded corners and both straight sides, as the design's own stored
// result has it; no face is taken away whole.
//
//   - 16 and 8: built; the result is the body cut by that plane (volume),
//     the bevel meets the cap 16 in from the edge and reaches the left and
//     right sides there, and the sloped side 8 down at the edge's ends;
//   - 3 and 8 (the reporter's control, built before): as before, the body
//     cut by its plane;
//   - the reporter's 6 mm rounding of the cap's edge along the left side
//     on the chamfered body (Tangent Chain on, rolling ball corners): built
//     (it was refused, the rounding's contact on the side running off the
//     side before it met the bevel); its section swept straight on until
//     it leaves the body (volume against the corner along the edge's line
//     outside its cylinder);
//   - a 6 mm rounding of the sloped edge with Tangent Chain off: its
//     cylinder carried on past both rounded corners (volume against the
//     corner along the edge's line outside it);
//   - a 5 mm bevel on an arched edge between 2 mm rounded corners.

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kHeight = 15.0;

// The design's sketch, its points as its solver left them (mm).
const gp_Pnt p2(5.797432569001665, -49.026249481136084, 0);
const gp_Pnt p3(46.79743256900167, -49.026249481136084, 0);
const gp_Pnt p11(46.79743256900167, 1.6548317997017736, 0);
const gp_Pnt c20(43.797432569001664, 1.6548317997017736, 0); // radius 3
const gp_Pnt p10(44.79589292220709, 4.483802800450447, 0);
const gp_Pnt p4(19.199926825490223, 13.517673187527015, 0);
const gp_Pnt c18(16.53736588360912, 5.973750518863918, 0); // radius 8
const gp_Pnt p5(11.52758876189255, 12.21090797965685, 0);
const gp_Pnt p8(6.9187661483579515, 8.509033490761034, 0);
const gp_Pnt c19(8.797432569001664, 6.17009944296368, 0); // radius 3
const gp_Pnt p7(5.797432569001666, 6.17009944296368, 0);

const double kLeft = p2.X();
const double kRight = p3.X();

// The profile's straight sides and arcs, by the sketch's curve names.
struct Side {
  std::string name;
  gp_Pnt a;
  gp_Pnt b;
  bool arc = false;
  gp_Pnt centre;
  double radius = 0.0;
};

std::vector<Side> sides() {
  const gp_Pnt none;
  return {{"c13", p2, p3, false, none, 0.0},  {"c14", p3, p11, false, none, 0.0},
          {"c20", p11, p10, true, c20, 3.0},   {"c16", p10, p4, false, none, 0.0},
          {"c18", p4, p5, true, c18, 8.0},     {"c17", p5, p8, false, none, 0.0},
          {"c19", p8, p7, true, c19, 3.0},     {"c15", p7, p2, false, none, 0.0}};
}

// The middle of an arc's shorter part.
gp_Pnt arc_middle(const Side& side) {
  const gp_Vec to(gp_Vec(side.centre, side.a).Normalized() + gp_Vec(side.centre, side.b).Normalized());
  return side.centre.Translated(to.Normalized() * side.radius);
}

TopoDS_Shape profile_body() {
  BRepBuilderAPI_MakeWire wire;
  for (const Side& side : sides()) {
    if (side.arc) {
      wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(side.a, arc_middle(side), side.b).Value()).Edge());
    } else {
      wire.Add(BRepBuilderAPI_MakeEdge(side.a, side.b).Edge());
    }
  }
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, kHeight)).Shape();
}

// The inward normal of the sloped side (from its line towards the body).
gp_Vec inward() { return gp_Vec(p10, c20).Normalized(); }

// The bevel's plane for `along` on the cap and `down` on the sloped side.
gp_Pln bevel_plane(double along, double down) {
  const gp_Vec in = inward() * along;
  const gp_Pnt a = p10.Translated(in).Translated(gp_Vec(0, 0, kHeight));
  const gp_Pnt b = p4.Translated(in).Translated(gp_Vec(0, 0, kHeight));
  const gp_Pnt c = p10.Translated(gp_Vec(0, 0, kHeight - down));
  const gp_Vec normal = gp_Vec(a, b).Crossed(gp_Vec(a, c));
  return gp_Pln(a, gp_Dir(normal));
}

double distance_to(const gp_Pln& plane, const gp_Pnt& p) { return plane.Distance(p); }

// The names of the body's faces: "start" and "end" (the bottom and the
// cap), the sides by their curves, "bevel" on `bevel`'s plane.
ShapePtr named(const TopoDS_Shape& body, const gp_Pln* bevel = nullptr) {
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face, false);
    std::string name;
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      if (std::abs(plane.Axis().Direction().Z()) > 1.0 - 1.0e-9) {
        name = std::abs(plane.Location().Z() - kHeight) < 1.0e-6 ? "end" : "start";
      } else if (bevel != nullptr && plane.Axis().Direction().IsParallel(bevel->Axis().Direction(), 1.0e-9) &&
                 distance_to(plane, bevel->Location()) < 1.0e-6) {
        name = "bevel";
      } else {
        for (const Side& side : sides()) {
          if (!side.arc && distance_to(plane, side.a) < 1.0e-6 && distance_to(plane, side.b) < 1.0e-6) {
            name = side.name;
          }
        }
      }
    } else if (surface.GetType() == GeomAbs_Cylinder) {
      const gp_Cylinder cylinder = surface.Cylinder();
      const gp_Pnt at = cylinder.Location();
      for (const Side& side : sides()) {
        if (side.arc && std::abs(cylinder.Radius() - side.radius) < 1.0e-6 &&
            std::hypot(at.X() - side.centre.X(), at.Y() - side.centre.Y()) < 1.0e-6) {
          name = side.name;
        }
      }
    }
    CHECK(!name.empty());
    faces.push_back({face, {name}});
  }
  return std::make_shared<Shape>(body, faces);
}

// The name of the edge whose middle is at p (empty when none is).
std::string edge_at(const Shape& shape, const gp_Pnt& p) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(shape.edge(i))) {
      continue;
    }
    const BRepAdaptor_Curve curve(shape.edge(i));
    if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p) < 1e-6) {
      return shape.edge_name(i);
    }
  }
  return {};
}

bool has_vertex_at(const Shape& shape, const gp_Pnt& p) {
  for (TopExp_Explorer v(shape.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) < 1e-5) {
      return true;
    }
  }
  return false;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int solids_of(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer s(shape, TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  return solids;
}

// The half-space past the bevel's plane (on the sloped side's side).
TopoDS_Shape past(const gp_Pln& plane) {
  const gp_Pnt edge_middle((p10.X() + p4.X()) / 2, (p10.Y() + p4.Y()) / 2, kHeight);
  return BRepPrimAPI_MakeHalfSpace(BRepBuilderAPI_MakeFace(plane).Face(), edge_middle).Solid();
}

// The body cut by the bevel's plane, as the design's stored result has it.
TopoDS_Shape cut_by(const TopoDS_Shape& body, const gp_Pln& plane) {
  BRepAlgoAPI_Cut cut(body, past(plane));
  return cut.Shape();
}

// Where the bevel's line on the cap meets the plane x = `x`.
gp_Pnt on_cap_at(double along, double x) {
  const gp_Pnt a = p10.Translated(inward() * along);
  const gp_Vec u = gp_Vec(p10, p4).Normalized();
  const double t = (x - a.X()) / u.X();
  return gp_Pnt(x, a.Y() + t * u.Y(), kHeight);
}

ChamferSet sloped_edge(const Shape& body, double along, double down) {
  ChamferSet set;
  set.edges = {edge_at(body, gp_Pnt((p10.X() + p4.X()) / 2, (p10.Y() + p4.Y()) / 2, kHeight))};
  set.spec.type = ChamferType::TwoDistances;
  set.spec.distance = along; // along the cap, the Reference Face
  set.spec.distance2 = down; // down the sloped side
  set.spec.reference_face = "end";
  set.tangent_chain = false;
  return set;
}

// The chamfer, the result's checks against the body cut by its plane.
ShapePtr chamfered(double along, double down) {
  const ShapePtr body = named(profile_body());
  const double before = volume_of(body->occt());
  const ChamferSet set = sloped_edge(*body, along, down);
  CHECK(!set.edges.front().empty());
  ShapePtr result;
  try {
    result = chamfer("C", *body, {set}, ChamferCorner::Chamfer);
  } catch (const std::exception& e) {
    std::fprintf(stderr, "chamfer %g and %g: %s\n", along, down, e.what());
    CHECK(false);
    return nullptr;
  }
  CHECK(result != nullptr);
  if (!result) {
    return nullptr;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solids_of(result->occt()) == 1);
  const gp_Pln plane = bevel_plane(along, down);
  CHECK_NEAR(volume_of(result->occt()), volume_of(cut_by(body->occt(), plane)));
  // The bevel's face, named after the edge, on its plane; no face of the
  // run-out's tools left.
  bool bevel = false;
  const std::string own = "C:chamfer(" + set.edges.front() + ")";
  for (int f = 0; f < result->face_count(); ++f) {
    for (const std::string& name : result->face_names(f)) {
      CHECK(name.find("C:runout") == std::string::npos);
      if (name == own || name.rfind(own + "#", 0) == 0) {
        bevel = true;
        const BRepAdaptor_Surface surface(result->face(f), false);
        CHECK(surface.GetType() == GeomAbs_Plane);
        if (surface.GetType() == GeomAbs_Plane) {
          CHECK(surface.Plane().Axis().Direction().IsParallel(plane.Axis().Direction(), 1.0e-6));
          CHECK(distance_to(plane, surface.Plane().Location()) < 1.0e-6);
        }
      }
    }
  }
  CHECK(bevel);
  // `down` on the sloped side at the edge's ends.
  CHECK(has_vertex_at(*result, p10.Translated(gp_Vec(0, 0, kHeight - down))));
  CHECK(has_vertex_at(*result, p4.Translated(gp_Vec(0, 0, kHeight - down))));
  // The input is left as it was.
  CHECK_NEAR(volume_of(body->occt()), before);
  return result;
}

void test_wide_bevel_past_the_rounded_corners() {
  const ShapePtr result = chamfered(16, 8);
  if (!result) {
    return;
  }
  // 16 in along the cap, reaching both straight sides there.
  CHECK(has_vertex_at(*result, on_cap_at(16, kRight)));
  CHECK(has_vertex_at(*result, on_cap_at(16, kLeft)));
  // Not the other way round (8 along the cap).
  CHECK(!has_vertex_at(*result, on_cap_at(8, kRight)));
}

void test_narrow_bevel_as_before() { chamfered(3, 8); }

void test_rounding_after_the_wide_bevel() {
  const gp_Pln plane = bevel_plane(16, 8);
  const ShapePtr body = named(cut_by(profile_body(), plane), &plane);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  // The cap's edge along the left side, from the bottom corner to the bevel.
  const gp_Pnt top = on_cap_at(16, kLeft);
  FilletSet set;
  set.edges = {edge_at(*body, gp_Pnt(kLeft, (p2.Y() + top.Y()) / 2, kHeight))};
  CHECK(!set.edges.front().empty());
  set.radius = 6;
  set.tangent_chain = true;
  const double before = volume_of(body->occt());
  ShapePtr result;
  try {
    result = fillet("R", *body, {set}, true);
  } catch (const std::exception& e) {
    std::fprintf(stderr, "the rounding after the wide bevel: %s\n", e.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solids_of(result->occt()) == 1);
  // The rounding along the left side's edge is its section swept straight
  // on until it leaves the body: the bevel cuts it off on the cap about 2
  // mm before the edge's end, while its contact on the side would meet the
  // bevel only 13 mm past it, after the side has ended in the corner
  // rounded with 3 (where the kernel could not end it). The result is
  // the body less what lies in the 6 by 6 corner along the edge's line
  // (x = left, z = the cap) outside the cylinder of 6 about it.
  const gp_Dir d(0, 1, 0);
  const gp_Vec in(6.0, 0, 0);
  const gp_Vec down(0, 0, -6.0);
  const gp_Pnt from(kLeft, p2.Y() - 100.0, kHeight);
  const double length = 200.0 + top.Y() - p2.Y();
  const TopoDS_Wire outline =
      BRepBuilderAPI_MakePolygon(from, from.Translated(in), from.Translated(in + down), from.Translated(down), true)
          .Wire();
  const TopoDS_Shape corner =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline, true).Face(), gp_Vec(d) * length).Shape();
  const gp_Pnt axis = from.Translated(in + down);
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(axis, d), 6.0, length).Shape();
  const TopoDS_Shape outside = BRepAlgoAPI_Cut(corner, cylinder).Shape();
  const double removed = volume_of(BRepAlgoAPI_Common(body->occt(), outside).Shape());
  CHECK(removed > 0.0);
  CHECK_NEAR(volume_of(result->occt()), before - removed);
  // The rounding's face, named after the edge, on that cylinder; no face
  // of the tools left.
  bool rounding = false;
  const std::string own = "R:fillet(" + set.edges.front() + ")";
  for (int f = 0; f < result->face_count(); ++f) {
    for (const std::string& name : result->face_names(f)) {
      CHECK(name.find("R:runout") == std::string::npos);
      if (name == own || name.rfind(own + "#", 0) == 0) {
        rounding = true;
        const BRepAdaptor_Surface surface(result->face(f), false);
        CHECK(surface.GetType() == GeomAbs_Cylinder);
        if (surface.GetType() == GeomAbs_Cylinder) {
          const gp_Cylinder c = surface.Cylinder();
          CHECK(std::abs(c.Radius() - 6.0) < 1.0e-6);
          CHECK(c.Axis().Direction().IsParallel(d, 1.0e-6));
          CHECK(gp_Lin(c.Axis()).Distance(axis) < 1.0e-6);
        }
      }
    }
  }
  CHECK(rounding);
  // The input is left as it was.
  CHECK_NEAR(volume_of(body->occt()), before);
}

// The 6 mm rounding of the same edge with Tangent Chain off: no rounding
// of 6 fits round the corners rounded with 3 its chain runs on into. The
// rounding's cylinder is carried on past both ends of the edge until it
// leaves the body: the result is the body less what lies in the 6 by 6
// corner along the edge's line outside that cylinder.
void test_wide_rounding_past_the_rounded_corners() {
  const ShapePtr body = named(profile_body());
  const double before = volume_of(body->occt());
  FilletSet set;
  set.edges = {edge_at(*body, gp_Pnt((p10.X() + p4.X()) / 2, (p10.Y() + p4.Y()) / 2, kHeight))};
  CHECK(!set.edges.front().empty());
  set.radius = 6;
  set.tangent_chain = false;
  ShapePtr result;
  try {
    result = fillet("R", *body, {set}, true);
  } catch (const std::exception& e) {
    std::fprintf(stderr, "rounding 6 with Tangent Chain off: %s\n", e.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solids_of(result->occt()) == 1);
  // The corner along the edge's line, 6 in and 6 down, without the
  // rounding's cylinder, from 100 before the edge to 100 past it.
  const gp_Dir d(gp_Vec(p10, p4));
  const gp_Vec in = inward() * 6.0;
  const gp_Vec down(0, 0, -6.0);
  const gp_Pnt from = p10.Translated(gp_Vec(0, 0, kHeight)).Translated(-gp_Vec(d) * 100.0);
  const double length = 200.0 + p10.Distance(p4);
  const TopoDS_Wire outline =
      BRepBuilderAPI_MakePolygon(from, from.Translated(in), from.Translated(in + down), from.Translated(down), true)
          .Wire();
  const TopoDS_Face square = BRepBuilderAPI_MakeFace(outline, true).Face();
  const TopoDS_Shape corner = BRepPrimAPI_MakePrism(square, gp_Vec(d) * length).Shape();
  const gp_Pnt axis = from.Translated(in + down);
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(axis, d), 6.0, length).Shape();
  const TopoDS_Shape outside = BRepAlgoAPI_Cut(corner, cylinder).Shape();
  const double removed = volume_of(BRepAlgoAPI_Common(body->occt(), outside).Shape());
  CHECK(removed > 0.0);
  CHECK_NEAR(volume_of(result->occt()), before - removed);
  // The rounding's face, named after the edge, on that cylinder; no face
  // of the run-out's tools left.
  bool rounding = false;
  const std::string own = "R:fillet(" + set.edges.front() + ")";
  for (int f = 0; f < result->face_count(); ++f) {
    for (const std::string& name : result->face_names(f)) {
      CHECK(name.find("R:runout") == std::string::npos);
      if (name == own || name.rfind(own + "#", 0) == 0) {
        rounding = true;
        const BRepAdaptor_Surface surface(result->face(f), false);
        CHECK(surface.GetType() == GeomAbs_Cylinder);
        if (surface.GetType() == GeomAbs_Cylinder) {
          const gp_Cylinder c = surface.Cylinder();
          CHECK(std::abs(c.Radius() - 6.0) < 1.0e-6);
          CHECK(c.Axis().Direction().IsParallel(d, 1.0e-6));
          CHECK(gp_Lin(c.Axis()).Distance(axis) < 1.0e-6);
        }
      }
    }
  }
  CHECK(rounding);
  // The input is left as it was.
  CHECK_NEAR(volume_of(body->occt()), before);
}

constexpr double kArchRadius = 40.0;
constexpr double kCornerRadius = 2.0;
constexpr double kHalfWidth = 20.0;
constexpr double kArchThickness = 10.0;
const gp_Pnt kArchCentre(0, -20.0, 0); // the top's centre

gp_Pnt corner_centre(double side) {
  const double dx = kHalfWidth - kCornerRadius;
  const double centre_radius = kArchRadius - kCornerRadius;
  return gp_Pnt(side * dx, kArchCentre.Y() + std::sqrt(centre_radius * centre_radius - dx * dx), 0);
}

// Where the arch meets one of its rounded corners.
gp_Pnt top_end(double side) {
  return kArchCentre.Translated(gp_Vec(kArchCentre, corner_centre(side)).Normalized() * kArchRadius);
}

TopoDS_Shape arched_body() {
  const gp_Pnt right_foot(kHalfWidth, 0, 0);
  const gp_Pnt left_foot(-kHalfWidth, 0, 0);
  const gp_Pnt right_side(kHalfWidth, corner_centre(1).Y(), 0);
  const gp_Pnt left_side(-kHalfWidth, corner_centre(-1).Y(), 0);
  const auto arc = [](const gp_Pnt& centre, double radius, const gp_Pnt& a, const gp_Pnt& b) {
    const gp_Vec to(gp_Vec(centre, a).Normalized() + gp_Vec(centre, b).Normalized());
    return BRepBuilderAPI_MakeEdge(
               GC_MakeArcOfCircle(a, centre.Translated(to.Normalized() * radius), b).Value())
        .Edge();
  };
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(left_foot, right_foot).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(right_foot, right_side).Edge());
  wire.Add(arc(corner_centre(1), kCornerRadius, right_side, top_end(1)));
  wire.Add(arc(kArchCentre, kArchRadius, top_end(1), top_end(-1)));
  wire.Add(arc(corner_centre(-1), kCornerRadius, top_end(-1), left_side));
  wire.Add(BRepBuilderAPI_MakeEdge(left_side, left_foot).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, kArchThickness)).Shape();
}

ShapePtr named_arched() {
  const TopoDS_Shape body = arched_body();
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face, false);
    std::string name;
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      const gp_Dir n = plane.Axis().Direction();
      if (std::abs(n.Z()) > 1.0 - 1.0e-9) {
        name = std::abs(plane.Location().Z() - kArchThickness) < 1.0e-6 ? "end" : "start";
      } else if (std::abs(n.X()) > 1.0 - 1.0e-9) {
        name = plane.Location().X() > 0 ? "right" : "left";
      } else {
        name = "bottom";
      }
    } else if (surface.GetType() == GeomAbs_Cylinder) {
      const gp_Cylinder cylinder = surface.Cylinder();
      if (cylinder.Radius() > kCornerRadius + 1.0) {
        name = "top";
      } else {
        name = cylinder.Location().X() > 0 ? "right_corner" : "left_corner";
      }
    }
    CHECK(!name.empty());
    faces.push_back({face, {name}});
  }
  return std::make_shared<Shape>(body, faces);
}

// The selected arc's bevel is a cone, including where it runs off the
// arc into the tighter corners. The original part lies within the
// arch's circle, so its intersection with the conical band is exactly
// the material to remove.
void test_curved_edge_past_the_rounded_corners() {
  const ShapePtr body = named_arched();
  const double before = volume_of(body->occt());
  const double width = 5.0;
  ChamferSet set;
  set.edges = {edge_at(*body, gp_Pnt(0, kArchCentre.Y() + kArchRadius, kArchThickness))};
  CHECK(!set.edges.front().empty());
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = width;
  set.tangent_chain = false;
  const ShapePtr result = chamfer("C", *body, {set}, ChamferCorner::Chamfer);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solids_of(result->occt()) == 1);
  const gp_Ax2 axis(kArchCentre.Translated(gp_Vec(0, 0, kArchThickness - width)), gp_Dir(0, 0, 1));
  const TopoDS_Shape outer = BRepPrimAPI_MakeCylinder(axis, kArchRadius, width).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeCone(axis, kArchRadius, kArchRadius - width, width).Shape();
  const TopoDS_Shape band = BRepAlgoAPI_Cut(outer, inner).Shape();
  const double removed = volume_of(BRepAlgoAPI_Common(body->occt(), band).Shape());
  CHECK(removed > 0.0);
  CHECK_NEAR(volume_of(result->occt()), before - removed);
  bool bevel = false;
  const std::string own = "C:chamfer(" + set.edges.front() + ")";
  for (int f = 0; f < result->face_count(); ++f) {
    for (const std::string& name : result->face_names(f)) {
      CHECK(name.find("C:runout") == std::string::npos);
      if (name == own || name.rfind(own + "#", 0) == 0) {
        bevel = true;
        CHECK(BRepAdaptor_Surface(result->face(f), false).GetType() == GeomAbs_Cone);
      }
    }
  }
  CHECK(bevel);
  CHECK_NEAR(volume_of(body->occt()), before);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_past_rounded_corners) {
  test::guarded("a bevel 16 wide past the rounded corners", test::test_wide_bevel_past_the_rounded_corners);
  test::guarded("a bevel 3 wide as before", test::test_narrow_bevel_as_before);
  test::guarded("the rounding after the wide bevel", test::test_rounding_after_the_wide_bevel);
  test::guarded("a rounding 6 wide past the rounded corners", test::test_wide_rounding_past_the_rounded_corners);
  test::guarded("a curved edge's bevel past the rounded corners", test::test_curved_edge_past_the_rounded_corners);
  if (test::failures == 0) {
    std::puts("test_chamfer_past_rounded_corners: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
