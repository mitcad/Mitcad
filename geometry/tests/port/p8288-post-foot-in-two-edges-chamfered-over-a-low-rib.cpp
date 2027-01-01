// SPDX-License-Identifier: MIT
// Port patch 8288 (W-288): the foot of a round post chamfered over a rib lower
// than the chamfer, the post's seam away from the rib, so that the foot is two
// edges in line.
//
// The walk past the foot's end came to a section whose contact on the post is
// singular and whose contact on the plate is not, asked for the tangents of
// both, and the chamfer was not built. 7963's own test has the seam over the
// rib, where the walk ends at the seam before that section.
//
// The reported body: a post of radius 10, 20 high, on a plate 60 x 60 x 5, and a
// rib 4 wide and 1 high, chamfered by 1.5. The same with two distances, which
// has its own way through the builder, and a wider post chamfered by 2. The
// boundary, built before too: a rib 0.01 lower than the chamfer, and one just as
// high, at which the chamfer ends. And the seam close beside the rib (W-306), where the
// join moved the short edge's contact a period off the post's face.
//
// The same foot over a round pin or a half-round bead (W-305, port patch 8305).
//
// Each result is one valid solid with the volume of the whole foot chamfered
// first and the rib joined after it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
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

// A post about the origin on its plate, its seam `seam` degrees from the x axis.
TopoDS_Shape post_on_plate(double radius, double seam) {
  const double a = seam * std::acos(-1.0) / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  return joined(BRepPrimAPI_MakeCylinder(axes, radius, 20.0).Shape(),
                BRepPrimAPI_MakeBox(gp_Pnt(-3 * radius, -3 * radius, -5), 6 * radius, 6 * radius, 5).Shape());
}

// What stands at the post's foot beside the y axis: a rib from inside the post
// outwards; a round pin of radius 2; the same with one on the other side; or a
// half-round bead of radius 1.
enum class Beside { Rib, Pin, TwoPins, Bead };

TopoDS_Shape beside(Beside what, double radius, double high) {
  const auto pin = [&](double y) {
    return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, y, 0), gp_Dir(0, 0, 1)), 2.0, high).Shape();
  };
  switch (what) {
    case Beside::Pin:
      return pin(radius + 1);
    case Beside::TwoPins:
      return BRepAlgoAPI_Fuse(pin(radius + 1), pin(-radius - 1)).Shape();
    case Beside::Bead: {
      const gp_Ax2 along(gp_Pnt(0, radius - 1, 0), gp_Dir(0, 1, 0));
      return BRepAlgoAPI_Common(BRepPrimAPI_MakeCylinder(along, 1.0, 15.0).Shape(),
                                BRepPrimAPI_MakeBox(gp_Pnt(-5, 0, 0), 10, 2 * radius + 20, 5).Shape())
        .Shape();
    }
    case Beside::Rib:
      break;
  }
  return BRepPrimAPI_MakeBox(gp_Pnt(-2, radius - 1, 0), 4, 15, high).Shape();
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

// The foot chamfered: on_plate along the plate, on_post up the post.
TopoDS_Shape chamfered_foot(const TopoDS_Shape& body, double radius, double on_plate, double on_post) {
  const std::vector<TopoDS_Edge> foot = foot_of(body, radius);
  if (on_plate == on_post) {
    return port::chamfered(body, foot, on_plate);
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  for (const TopoDS_Edge& edge : foot) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(on_plate, on_post, edge, plate_at(body, edge));
    }
  }
  return port::built(chamfer, "chamfer of two distances");
}

struct Foot {
  const char* what;
  double      radius, seam, high, on_plate, on_post;
  Beside      kind = Beside::Rib;
};

void check_foot(const Foot& foot) {
  const TopoDS_Shape whole = post_on_plate(foot.radius, foot.seam);
  const TopoDS_Shape tool  = beside(foot.kind, foot.radius, foot.high);
  const TopoDS_Shape body  = joined(whole, tool);
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  CHECK(foot_of(body, foot.radius).size() == 2);
  const double       before = port::volume_of(body);
  const TopoDS_Shape first  = chamfered_foot(whole, foot.radius, foot.on_plate, foot.on_post);
  CHECK(port::valid(first));
  const TopoDS_Shape result = chamfered_foot(body, foot.radius, foot.on_plate, foot.on_post);
  std::printf("%s: %s\n", foot.what, result.IsNull() ? "not built" : "built");
  CHECK(port::valid(result));
  if (first.IsNull() || result.IsNull()) {
    return;
  }
  const double wanted = port::volume_of(BRepAlgoAPI_Fuse(first, tool).Shape());
  const double volume = port::volume_of(result);
  std::printf("  volume %.6f of %.6f\n", volume, wanted);
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_foot_in_two_edges_over_a_low_rib() {
  for (const Foot& foot : {
         Foot{"the reported post, seam at -90", 10, -90, 1, 1.5, 1.5},
         Foot{"the reported post, seam at 0", 10, 0, 1, 1.5, 1.5},
         Foot{"seam at 70, close beside the rib", 10, 70, 1, 1.5, 1.5},
         Foot{"seam at 55, the short edge just short enough", 10, 55, 1, 1.5, 1.5},
         Foot{"1.2 along the plate, 1.5 up the post", 10, -90, 1, 1.2, 1.5},
         Foot{"a post of radius 20, by 2, seam at 80", 20, 80, 1, 2, 2},
         Foot{"a post of radius 20, by 2", 20, -90, 1, 2, 2},
         Foot{"rib 0.01 lower than the chamfer", 10, -90, 1.49, 1.5, 1.5},
         Foot{"rib as high as the chamfer", 10, -90, 1.5, 1.5, 1.5},
       }) {
    check_foot(foot);
  }
}

// (W-305, port patch 8305) The walk past the foot's end at a pin starts a hair
// before that end, and its surface could not be approximated: not built. Over the
// bead the solid was not valid when 8288 was made; 8289's join is right.
void test_foot_in_two_edges_over_a_round_pin_or_a_bead() {
  for (const Foot& foot : {
         Foot{"a pin, seam at -90", 10, -90, 1, 1.5, 1.5, Beside::Pin},
         Foot{"a pin, seam at 78, close beside it", 10, 78, 1, 1.5, 1.5, Beside::Pin},
         Foot{"a pin, 1.2 along the plate, 1.5 up the post", 10, -90, 1, 1.2, 1.5, Beside::Pin},
         Foot{"a pin 0.01 lower than the chamfer", 10, -90, 1.49, 1.5, 1.5, Beside::Pin},
         Foot{"a pin as high as the chamfer", 10, -90, 1.5, 1.5, 1.5, Beside::Pin},
         Foot{"two pins, seam over one", 10, -90, 1, 1.5, 1.5, Beside::TwoPins},
         Foot{"a half-round bead, seam at -90", 10, -90, 1, 1.5, 1.5, Beside::Bead},
       }) {
    check_foot(foot);
  }
}

} // namespace

MITCAD_PORT_TEST("8288", test_foot_in_two_edges_over_a_low_rib);
MITCAD_PORT_TEST("8288", test_foot_in_two_edges_over_a_round_pin_or_a_bead);
