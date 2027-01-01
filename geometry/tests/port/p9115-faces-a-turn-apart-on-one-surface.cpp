// SPDX-License-Identifier: MIT
// Port patch 9115 (W-1115): two faces on one periodic surface, one a turn of it further than the other.
//
// A whole cylinder and a part of it from 240 to 480 degrees lie on one surface object, as a rounding's
// result and the body it was made on can. An edge has one curve for a surface, so the pieces of the part's
// face got straight edges a turn beside their arcs, were not recognised as the cylinder's, and the cut
// gave the cylinder back whole: valid, without an error.
//
// A sphere, whose edges at the poles have no length, is the second geometry, the general fuse the other caller.

#include <cmath>
#include <cstdio>
#include <functional>
#include <vector>

#include <BOPAlgo_Operation.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

using Surface = occ::handle<Geom_Surface>;
using Curve   = occ::handle<Geom2d_Curve>;

constexpr double kRadius = 10.0;
constexpr double kHeight = 20.0;

bool is_flat(const TopoDS_Face& face) { return BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Plane; }

// Puts the body's one face that is not flat on `surface`, its curves moved there by (du, dv).
void put_on(const TopoDS_Shape& body, const Surface& surface, double du, double dv) {
  struct OnFace {
    TopoDS_Edge edge;
    Curve       forward, reversed;
    double      first = 0.0, last = 0.0;
  };
  const auto moved = [&](const Curve& curve) {
    const Curve copy = occ::down_cast<Geom2d_Curve>(curve->Copy());
    copy->Translate(gp_Vec2d(du, dv));
    return copy;
  };
  BRep_Builder builder;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current().Oriented(TopAbs_FORWARD));
    if (is_flat(face)) {
      continue;
    }
    TopLoc_Location                                               place;
    const Surface                                                 before = BRep_Tool::Surface(face, place);
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(face, TopAbs_EDGE, edges);
    std::vector<OnFace> all;
    for (int i = 1; i <= edges.Extent(); ++i) {
      OnFace one;
      one.edge    = TopoDS::Edge(edges(i).Oriented(TopAbs_FORWARD));
      one.forward = moved(BRep_Tool::CurveOnSurface(one.edge, face, one.first, one.last));
      if (BRep_Tool::IsClosed(one.edge, face)) {
        one.reversed =
          moved(BRep_Tool::CurveOnSurface(TopoDS::Edge(one.edge.Reversed()), face, one.first, one.last));
      }
      all.push_back(one);
    }
    builder.UpdateFace(face, surface, place, BRep_Tool::Tolerance(face));
    for (const OnFace& one : all) {
      const double tolerance = BRep_Tool::Tolerance(one.edge);
      builder.UpdateEdge(one.edge, Curve(), before, place, tolerance);
      if (one.reversed.IsNull()) {
        builder.UpdateEdge(one.edge, one.forward, face, tolerance);
      } else {
        builder.UpdateEdge(one.edge, one.forward, one.reversed, face, tolerance);
      }
      builder.Range(one.edge, face, one.first, one.last);
    }
  }
}

gp_Ax2 turned(double from, double z) {
  return gp_Ax2(gp_Pnt(0.0, 0.0, z), gp_Dir(0.0, 0.0, 1.0), gp_Dir(std::cos(from), std::sin(from), 0.0));
}

// The cylinder from `from` on by `angle` and from z to z + kHeight, its round face on `surface`.
TopoDS_Shape cylinder(const Surface& surface, double from, double angle, double z = 0.0) {
  const TopoDS_Shape body = BRepPrimAPI_MakeCylinder(turned(from, z), kRadius, kHeight, angle).Shape();
  put_on(body, surface, from, z);
  return body;
}

TopoDS_Shape ball(const Surface& surface, double from, double angle) {
  const TopoDS_Shape body = BRepPrimAPI_MakeSphere(turned(from, 0.0), kRadius, angle).Shape();
  put_on(body, surface, from, 0.0);
  return body;
}

Surface a_cylinder() { return new Geom_CylindricalSurface(gp_Ax3(turned(0.0, 0.0)), kRadius); }

Surface a_sphere() { return new Geom_SphericalSurface(gp_Ax3(turned(0.0, 0.0)), kRadius); }

double volume_of_part(double angle, double height) { return 0.5 * angle * kRadius * kRadius * height; }

// Where the curves of the body's edges lie on its faces.
std::vector<double> curves_of(const TopoDS_Shape& body) {
  std::vector<double> all;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      double      first = 0.0, last = 0.0;
      const Curve curve =
        BRep_Tool::CurveOnSurface(TopoDS::Edge(e.Current()), TopoDS::Face(f.Current()), first, last);
      if (!curve.IsNull()) {
        const gp_Pnt2d middle = curve->Value(0.5 * (first + last));
        all.insert(all.end(), {middle.X(), middle.Y(), first, last});
      }
    }
  }
  return all;
}

// Checks one operation: valid, the volume, and with `is_kept` the arguments as they were.
TopoDS_Shape check(const char* name, BOPAlgo_Operation kind, const TopoDS_Shape& first, const TopoDS_Shape& second,
                   double volume, bool is_kept = true) {
  const std::vector<double>      before_first = curves_of(first), before_second = curves_of(second);
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(first);
  tools.Append(second);
  BRepAlgoAPI_BooleanOperation operation;
  operation.SetOperation(kind);
  operation.SetArguments(arguments);
  operation.SetTools(tools);
  operation.SetNonDestructive(is_kept);
  operation.Build();
  CHECK(operation.IsDone() && !operation.HasErrors());
  if (!operation.IsDone() || operation.HasErrors()) {
    std::printf("%s: no result\n", name);
    return TopoDS_Shape();
  }
  const TopoDS_Shape result   = operation.Shape();
  const int          solids   = port::count_of(result, TopAbs_SOLID);
  const double       found    = solids == 0 ? 0.0 : port::volume_of(result);
  const bool         is_valid = port::valid(result);
  std::printf("%s%s: valid %d, %d solid(s), volume %.6f of %.6f\n", name, is_kept ? "" : ", arguments may change",
              is_valid ? 1 : 0, solids, found, volume);
  CHECK(is_valid);
  CHECK(solids == (volume > 0.0 ? 1 : 0));
  CHECK(std::abs(found - volume) < 1e-5 * (1.0 + volume));
  if (is_kept) {
    CHECK(curves_of(first) == before_first);
    CHECK(curves_of(second) == before_second);
  }
  return result;
}

using Maker = std::function<TopoDS_Shape(const Surface&)>;

// The operations of the two in both orders, which have the volume `common` in common: each on new
// bodies on one surface, as an operation may change them where it is allowed to.
void check_all(const std::function<Surface()>& surface, const Maker& first, const Maker& second, double volume_first,
               double volume_second, double common, bool is_kept = true) {
  const struct {
    const char*       name;
    BOPAlgo_Operation kind;
    bool              is_turned;
    double            volume;
  } cases[] = {
    {"first less second", BOPAlgo_CUT, false, volume_first - common},
    {"second less first", BOPAlgo_CUT, true, volume_second - common},
    {"common", BOPAlgo_COMMON, false, common},
    {"common, turned round", BOPAlgo_COMMON, true, common},
    {"fused", BOPAlgo_FUSE, false, volume_first + volume_second - common},
    {"fused, turned round", BOPAlgo_FUSE, true, volume_first + volume_second - common},
  };
  for (const auto& one : cases) {
    const Surface      shared = surface();
    const TopoDS_Shape a = first(shared), b = second(shared);
    check(one.name, one.kind, one.is_turned ? b : a, one.is_turned ? a : b, one.volume, is_kept);
  }
}

constexpr double kFrom = 4.0 * kPi / 3.0;

TopoDS_Shape whole_cylinder(const Surface& surface) { return cylinder(surface, 0.0, 2.0 * kPi); }

TopoDS_Shape part_past_the_turn(const Surface& surface) { return cylinder(surface, kFrom, kFrom); }

// The reported case: the part ends where the cylinder does.
void test_part_past_the_turn() {
  const double whole = volume_of_part(2.0 * kPi, kHeight), part = volume_of_part(kFrom, kHeight);
  check_all(a_cylinder, whole_cylinder, part_past_the_turn, whole, part, part);
  check_all(a_cylinder, whole_cylinder, part_past_the_turn, whole, part, part, false);
}

// The part stands out: some of its edges and faces do not come near the cylinder.
void test_part_that_stands_out() {
  check_all(
    a_cylinder, whole_cylinder, [](const Surface& surface) { return cylinder(surface, kFrom, kFrom, 0.5 * kHeight); },
    volume_of_part(2.0 * kPi, kHeight), volume_of_part(kFrom, kHeight), volume_of_part(kFrom, 0.5 * kHeight));
}

// Two halves: one from 0 to 180 degrees, one from 180 to 360. Their edges at 0 and at 360 are one.
void test_halves_that_close_the_turn() {
  const double half = volume_of_part(kPi, kHeight);
  check_all(
    a_cylinder, [](const Surface& surface) { return cylinder(surface, 0.0, kPi); },
    [](const Surface& surface) { return cylinder(surface, kPi, kPi); }, half, half, 0.0);
}

void test_ball() {
  const double whole = 4.0 / 3.0 * kPi * kRadius * kRadius * kRadius;
  check_all(
    a_sphere, [](const Surface& surface) { return ball(surface, 0.0, 2.0 * kPi); },
    [](const Surface& surface) { return ball(surface, kFrom, kFrom); }, whole, whole * 2.0 / 3.0, whole * 2.0 / 3.0);
}

// Within one turn nothing is copied: the round faces stay on the surface of the two.
void test_part_within_the_turn_keeps_the_surface() {
  const double whole = volume_of_part(2.0 * kPi, kHeight), part = volume_of_part(kFrom, kHeight);
  for (const BOPAlgo_Operation kind : {BOPAlgo_CUT, BOPAlgo_FUSE}) {
    const Surface      shared = a_cylinder();
    const TopoDS_Shape result = check("within the turn", kind, whole_cylinder(shared), cylinder(shared, 0.0, kFrom),
                                      kind == BOPAlgo_CUT ? whole - part : whole);
    int round = 0;
    for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Face& face = TopoDS::Face(f.Current());
      if (!is_flat(face)) {
        TopLoc_Location place;
        ++round;
        CHECK(BRep_Tool::Surface(face, place) == shared);
      }
    }
    CHECK(round > 0);
  }
}

void test_general_fuse() {
  const Surface                  shared = a_cylinder();
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(whole_cylinder(shared));
  arguments.Append(part_past_the_turn(shared));
  BRepAlgoAPI_BuilderAlgo fuse;
  fuse.SetArguments(arguments);
  fuse.SetNonDestructive(true);
  fuse.Build();
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return;
  }
  const TopoDS_Shape result = fuse.Shape();
  const double       whole = volume_of_part(2.0 * kPi, kHeight), found = port::volume_of(result);
  std::printf("general fuse: %d solids, volume %.6f of %.6f\n", port::count_of(result, TopAbs_SOLID), found, whole);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 2);
  CHECK(std::abs(found - whole) < 1e-5 * whole);
}

} // namespace

MITCAD_PORT_TEST("9115", test_part_past_the_turn);
MITCAD_PORT_TEST("9115", test_part_that_stands_out);
MITCAD_PORT_TEST("9115", test_halves_that_close_the_turn);
MITCAD_PORT_TEST("9115", test_ball);
MITCAD_PORT_TEST("9115", test_part_within_the_turn_keeps_the_surface);
MITCAD_PORT_TEST("9115", test_general_fuse);
