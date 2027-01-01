// SPDX-License-Identifier: MIT
// Port patch 8483 (W-483): a round post's foot, chamfered or rounded over a low
// round pin whose far side only touches the blend's contact on the plate, or
// ends a hair before it, so that the pin stands wholly under the blend.
//
// The reported body: a post of radius 10, 20 high, on a plate 60 x 60 x 5, and a
// pin of radius 1 about (0, 10.5), 1 high; the foot chamfered by 1.5. The pin and
// the contact both reach 11.5 from the axis. It was not built with the post's
// seam over the pin, and not valid and 36.76 mm3 short with the seam away from
// it. A pin that reaches 0.1 or 0.00001 less was not built at all.
//
// The nearest cases: a pin that reaches a little more (built before too), two
// distances, a wider post by 2, a pin on either side, a very low pin, whose hole
// leaves the contact slowest, the post's seam beside the pin and under a wide
// one, and the rounding, which is another surface and another builder.
//
// Each result is one valid solid with the volume of the whole foot blended
// first and the pin joined after it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// Two bodies joined, the faces and edges of one surface or curve merged.
TopoDS_Shape joined(const TopoDS_Shape& body, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Fuse fuse(body, tool);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  fuse.SimplifyResult(true, true);
  return fuse.Shape();
}

enum class Blend { Chamfer, Rounding };

// A post on its plate, its seam `seam` degrees from the x axis, and a pin `high`
// high on the y axis that reaches `past` mm past the blend's contact on the plate.
struct Foot {
  const char* what;
  double      seam, past;
  double      radius = 10, on_plate = 1.5, on_post = 1.5, pin = 1;
  bool        two_pins = false;
  Blend       blend    = Blend::Chamfer;
  double      high     = 1;
};

TopoDS_Shape post_on_plate(double radius, double seam) {
  const double a = seam * std::acos(-1.0) / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  return joined(BRepPrimAPI_MakeCylinder(axes, radius, 20.0).Shape(),
                BRepPrimAPI_MakeBox(gp_Pnt(-3 * radius, -3 * radius, -5), 6 * radius, 6 * radius, 5).Shape());
}

TopoDS_Shape pins_of(const Foot& foot) {
  const double y   = foot.radius + foot.on_plate + foot.past - foot.pin;
  const auto   pin = [&](double at) {
    return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, at, 0), gp_Dir(0, 0, 1)), foot.pin, foot.high).Shape();
  };
  return foot.two_pins ? BRepAlgoAPI_Fuse(pin(y), pin(-y)).Shape() : pin(y);
}

// The edges of the post's foot, at the height 0.
std::vector<TopoDS_Edge> foot_of(const TopoDS_Shape& body, double radius) {
  std::vector<TopoDS_Edge> foot;
  for (const TopoDS_Edge& edge : port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z()) < 1e-6; })) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - radius) < 1e-6) {
      foot.push_back(edge);
    }
  }
  return foot;
}

// The flat face that an edge of the foot borders: the plate's.
TopoDS_Face plate_at(const TopoDS_Shape& body, const TopoDS_Edge& edge) {
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
      continue;
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      if (e.Current().IsSame(edge)) {
        return face;
      }
    }
  }
  return TopoDS_Face();
}

TopoDS_Shape blended(const TopoDS_Shape& body, const Foot& of) {
  const std::vector<TopoDS_Edge> foot = foot_of(body, of.radius);
  if (of.blend == Blend::Rounding) {
    return port::rounded(body, foot, of.on_plate);
  }
  if (of.on_plate == of.on_post) {
    return port::chamfered(body, foot, of.on_plate);
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  for (const TopoDS_Edge& edge : foot) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(of.on_plate, of.on_post, edge, plate_at(body, edge));
    }
  }
  return port::built(chamfer, "chamfer of two distances");
}

void check_foot(const Foot& foot) {
  const TopoDS_Shape whole = post_on_plate(foot.radius, foot.seam);
  const TopoDS_Shape pins  = pins_of(foot);
  const TopoDS_Shape body  = joined(whole, pins);
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  const double       before = port::volume_of(body);
  const TopoDS_Shape first  = blended(whole, foot);
  CHECK(port::valid(first));
  const TopoDS_Shape result = blended(body, foot);
  std::printf("%s: %s\n", foot.what, result.IsNull() ? "not built" : "built");
  CHECK(port::valid(result));
  if (first.IsNull() || result.IsNull()) {
    return;
  }
  const double wanted = port::volume_of(BRepAlgoAPI_Fuse(first, pins).Shape());
  const double volume = port::volume_of(result);
  std::printf("  volume %.6f of %.6f\n", volume, wanted);
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_foot_over_a_pin_that_touches_the_contact() {
  for (const Foot& foot : {
         Foot{"the reported pin, seam over it", 90, 0},
         Foot{"the reported pin, seam away from it", -90, 0},
         Foot{"1.2 along the plate, 1.5 up the post", -90, 0, 10, 1.2, 1.5},
         Foot{"a post of radius 20, by 2, a pin of radius 1.5", -90, 0, 20, 2, 2, 1.5},
         Foot{"a pin on either side", -90, 0, 10, 1.5, 1.5, 1, true},
         Foot{"a pin 0.2 high", -90, 0, 10, 1.5, 1.5, 1, false, Blend::Chamfer, 0.2},
         Foot{"seam beside the pin", 80, 0},
         Foot{"a pin of radius 3, seam under it but not in its middle", 88, 0, 10, 1.5, 1.5, 3},
         Foot{"rounded by 1.5, seam over the pin", 90, 0, 10, 1.5, 1.5, 1, false, Blend::Rounding},
       }) {
    check_foot(foot);
  }
}

void test_foot_over_a_pin_wholly_under_the_blend() {
  for (const Foot& foot : {
         Foot{"0.1 less, seam over the pin", 90, -0.1},
         Foot{"0.1 less, seam away from it", -90, -0.1},
         Foot{"0.1 less, seam beside the pin", 80, -0.1},
         Foot{"0.1 less, a pin on either side", -90, -0.1, 10, 1.5, 1.5, 1, true},
         Foot{"0.0000001 less, seam away from it", -90, -1e-7},
         Foot{"0.00001 less, seam away from it", -90, -1e-5},
         Foot{"0.1 more, seam away from it", -90, 0.1},
         Foot{"0.1 less, rounded by 1.5", -90, -0.1, 10, 1.5, 1.5, 1, false, Blend::Rounding},
       }) {
    check_foot(foot);
  }
}

} // namespace

MITCAD_PORT_TEST("8483", test_foot_over_a_pin_that_touches_the_contact);
MITCAD_PORT_TEST("8483", test_foot_over_a_pin_wholly_under_the_blend);
