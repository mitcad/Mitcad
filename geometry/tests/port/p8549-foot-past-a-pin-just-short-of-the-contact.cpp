// SPDX-License-Identifier: MIT
// Port patch 8549 (W-549): a round post's foot, chamfered or rounded past a round
// pin higher than the blend whose far side ends less than 0.001 mm before the
// blend's contact on the plate: the blend goes on past the pin in a neck as narrow
// as that.
//
// The reported body: a post of radius 10, 20 high, on a plate 60 x 60 x 5, and a pin
// of radius 1 about (0, 10.4999), 3 high; the foot chamfered by 1.5, its contact on
// the plate 11.5 from the axis, 0.0001 past the pin. The solid was valid, 0.224 mm3
// short, with a tolerance of 0.11. With 0.001 between them it was right.
//
// The nearest cases: necks of 0.0002, 0.00005 and 0.00001, the post's seam over the
// pin, a wider post by 2, a pin on either side, the rounding, and necks of 0.001 and
// 0.1, which were right before.
//
// Each result is one valid solid with the volume of the whole foot blended first and
// the pin joined after it, and no tolerance as wide as the wrong corners had.
//
// A neck narrower than 0.0000001, which the kernel does not tell from none, is not
// built or not valid, never valid and short. A rib that much lower than the blend is
// built as one just as high.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAbs_CurveType.hxx>
#include <TopoDS_Edge.hxx>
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

// A post on its plate, its seam `seam` degrees from the x axis, its foot blended by
// `size`, and a pin on the y axis that ends `neck` before the contact on the plate.
struct Foot {
  const char* what;
  double      seam, neck;
  double      radius = 10, size = 1.5, pin = 1;
  bool        two_pins = false, rounding = false;
};

TopoDS_Shape post_on_plate(double radius, double seam) {
  const double a = seam * std::acos(-1.0) / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  return joined(BRepPrimAPI_MakeCylinder(axes, radius, 20.0).Shape(),
                BRepPrimAPI_MakeBox(gp_Pnt(-3 * radius, -3 * radius, -5), 6 * radius, 6 * radius, 5).Shape());
}

TopoDS_Shape pins_of(const Foot& foot) {
  const double y   = foot.radius + foot.size - foot.neck - foot.pin;
  const auto   pin = [&](double at) {
    return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, at, 0), gp_Dir(0, 0, 1)), foot.pin, 2 * foot.size).Shape();
  };
  return foot.two_pins ? BRepAlgoAPI_Fuse(pin(y), pin(-y)).Shape() : pin(y);
}

// The post's foot, at the height 0, blended.
TopoDS_Shape blended(const TopoDS_Shape& body, const Foot& of) {
  std::vector<TopoDS_Edge> foot;
  for (const TopoDS_Edge& edge : port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z()) < 1e-6; })) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - of.radius) < 1e-6) {
      foot.push_back(edge);
    }
  }
  return of.rounding ? port::rounded(body, foot, of.size) : port::chamfered(body, foot, of.size);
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
  std::printf("  volume %.6f of %.6f, tolerance %.7f\n", volume, wanted, port::max_tolerance(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
  CHECK(port::max_tolerance(result) <= 1e-2);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_foot_past_a_high_pin_just_inside_the_contact() {
  for (const Foot& foot : {
         Foot{"the reported pin, 0.0001 before the contact", -90, 1e-4},
         Foot{"the post's seam over the pin", 90, 1e-4},
         Foot{"0.0002 before the contact", -90, 2e-4},
         Foot{"0.00005 before the contact", -90, 5e-5},
         Foot{"0.00001 before the contact", -90, 1e-5},
         Foot{"a post of radius 20, by 2, a pin of radius 1.5", -90, 1e-4, 20, 2, 1.5},
         Foot{"a pin on either side", -90, 1e-4, 10, 1.5, 1, true},
         Foot{"rounded by 1.5", -90, 1e-4, 10, 1.5, 1, false, true},
         Foot{"0.001 before the contact", -90, 1e-3},
         Foot{"0.1 before the contact", -90, 0.1},
       }) {
    check_foot(foot);
  }
}

void test_what_the_kernel_does_not_tell_from_touching() {
  for (const double neck : {5e-8, 2e-8}) {
    const Foot         foot{"narrower than told apart", -90, neck};
    const TopoDS_Shape whole = post_on_plate(foot.radius, foot.seam);
    const TopoDS_Shape pins  = pins_of(foot);
    const TopoDS_Shape made  = blended(joined(whole, pins), foot);
    CHECK(!port::valid(made)
          || std::abs(port::volume_of(made) - port::volume_of(BRepAlgoAPI_Fuse(blended(whole, foot), pins).Shape()))
               <= 1e-3);

    const TopoDS_Shape post = post_on_plate(10, 90);
    const TopoDS_Shape rib  = BRepPrimAPI_MakeBox(gp_Pnt(-2, 9, 0), 4, 15, 1.5 - neck).Shape();
    const TopoDS_Shape over = blended(joined(post, rib), foot);
    CHECK(port::valid(over));
    if (!over.IsNull()) {
      CHECK(std::abs(port::volume_of(over) - port::volume_of(BRepAlgoAPI_Fuse(blended(post, foot), rib).Shape()))
            <= 1e-3);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("8549", test_what_the_kernel_does_not_tell_from_touching);
MITCAD_PORT_TEST("8549", test_foot_past_a_high_pin_just_inside_the_contact);
