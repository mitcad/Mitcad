// SPDX-License-Identifier: MIT
// Port patch 8253 (W-253): a rounding or chamfer that succeeds leaves the body it was
// given as it was.
//
// The body of port patch 7846's test: a boss, round (radius 10) or a cone (12 at its foot,
// 8 at its top), 20 high, a web 12 high from it, and a channel 10 wide and 9 deep cut
// along the web up to the boss. The channel's rim at y = 5 is rounded with 1.5. The boss's
// seam ends on the web's top circle a little before the rim's contact there: the rounding
// widens the vertex at the seam's end, which its result shares with the body (0.013 mm,
// from 1e-7, with the seam 0.0073 mm before the contact).
//
// The rim and the upright edge at its end, rounded together on the same body after that,
// came out 0.0016 mm3 too large, or were not done with the seam 0.0005 mm before the
// contact. The volumes wanted are those of a body on which nothing was rounded before
// (port test 7846).

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

using Shapes = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

constexpr double kTop     = 12.0; // the web's top
constexpr double kChannel = 5.0;  // half the channel's width
constexpr double kSize    = 1.5;

TopoDS_Shape merged(BRepAlgoAPI_BooleanOperation& operation) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  operation.SimplifyResult(true, true);
  return operation.Shape();
}

TopoDS_Shape boss(bool conical, double angle) {
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(angle), std::sin(angle), 0));
  if (conical) {
    return BRepPrimAPI_MakeCone(axes, 12.0, 8.0, 20.0).Shape();
  }
  return BRepPrimAPI_MakeCylinder(axes, 10.0, 20.0).Shape();
}

// `angle`: where the boss's seam lies, in radians.
TopoDS_Shape boss_with_channelled_web(bool conical, double angle) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, 3), gp_Pnt(50, kChannel, kTop)).Shape();
  BRepAlgoAPI_Cut    end(box, boss(conical, 0.0));
  const TopoDS_Shape channel = merged(end);
  const TopoDS_Shape web     = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(40, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, boss(conical, angle));
  const TopoDS_Shape whole = merged(join);
  if (channel.IsNull() || whole.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, channel);
  return merged(cut);
}

double tolerance_of(const TopoDS_Shape& shape) {
  switch (shape.ShapeType()) {
  case TopAbs_VERTEX:
    return BRep_Tool::Tolerance(TopoDS::Vertex(shape));
  case TopAbs_EDGE:
    return BRep_Tool::Tolerance(TopoDS::Edge(shape));
  case TopAbs_FACE:
    return BRep_Tool::Tolerance(TopoDS::Face(shape));
  default:
    return 0.0;
  }
}

std::vector<double> tolerances_of(const Shapes& shapes) {
  std::vector<double> tolerances;
  for (int i = 1; i <= shapes.Extent(); ++i) {
    tolerances.push_back(tolerance_of(shapes(i)));
  }
  return tolerances;
}

int changed_in(const Shapes& shapes, const std::vector<double>& before) {
  int changed = 0;
  for (int i = 1; i <= shapes.Extent(); ++i) {
    changed += tolerance_of(shapes(i)) != before[static_cast<std::size_t>(i - 1)] ? 1 : 0;
  }
  return changed;
}

// The history of a blend made on a body: every face of the body is deleted or has an image
// in the result, or is in it itself; every face of the result comes from one of them or
// from a blended edge or its ends. How many of the body's vertices are in the result as
// copies with a wider tolerance, told as their images.
template <typename Maker>
int copies_told(Maker& maker, const Shapes& body, const std::vector<TopoDS_Edge>& edges) {
  Shapes result;
  TopExp::MapShapes(maker.Shape(), result);
  Shapes told;
  int    untold = 0, outside = 0, copies = 0;
  for (int i = 1; i <= body.Extent(); ++i) {
    const TopoDS_Shape& shape = body(i);
    if (shape.ShapeType() != TopAbs_FACE && shape.ShapeType() != TopAbs_EDGE && shape.ShapeType() != TopAbs_VERTEX) {
      continue;
    }
    bool imaged = result.Contains(shape);
    if (imaged) {
      told.Add(shape);
    }
    int images = 0;
    for (const TopoDS_Shape& image : maker.Modified(shape)) {
      ++images;
      if (result.Contains(image)) {
        imaged = true;
        told.Add(image);
      } else {
        ++outside;
      }
      if (shape.ShapeType() == TopAbs_VERTEX) {
        const double apart = BRep_Tool::Pnt(TopoDS::Vertex(shape)).Distance(BRep_Tool::Pnt(TopoDS::Vertex(image)));
        CHECK(apart == 0.0);
        copies += tolerance_of(image) > tolerance_of(shape) ? 1 : 0;
      }
    }
    // (A vertex is in the result itself or as its copy, not as both.)
    CHECK(shape.ShapeType() != TopAbs_VERTEX || images == 0 || !result.Contains(shape));
    if (shape.ShapeType() == TopAbs_FACE && !imaged && !maker.IsDeleted(shape)) {
      ++untold;
    }
    if (images > 0) {
      CHECK(!maker.IsDeleted(shape));
    }
  }
  for (const TopoDS_Edge& edge : edges) {
    for (const TopoDS_Shape& from :
         {TopoDS_Shape(edge), TopoDS_Shape(TopExp::FirstVertex(edge)), TopoDS_Shape(TopExp::LastVertex(edge))}) {
      for (const TopoDS_Shape& made : maker.Generated(from)) {
        if (result.Contains(made)) {
          told.Add(made);
        } else {
          ++outside;
        }
      }
    }
  }
  int unknown = 0;
  for (int i = 1; i <= result.Extent(); ++i) {
    unknown += result(i).ShapeType() == TopAbs_FACE && !told.Contains(result(i)) ? 1 : 0;
  }
  std::printf("  history: %d faces of the body without an image, %d images outside the result, %d faces of the "
              "result from nowhere, %d vertices copied wider\n",
              untold, outside, unknown, copies);
  CHECK(untold == 0);
  CHECK(outside == 0);
  CHECK(unknown == 0);
  return copies;
}

struct Wanted {
  double rim;  // the rim alone rounded
  double both; // and the upright edge at its end
};

// `before_contact`: how far the seam ends before the rim's contact, in mm along the boss's
// circle of the radius `at_top`: the rim's rounding widens the vertex at the seam's end.
void check_same_body(bool conical, double at_top, double before_contact, const Wanted& wanted) {
  const double       angle = std::asin((kChannel + kSize) / at_top) - before_contact / at_top;
  const TopoDS_Shape body  = boss_with_channelled_web(conical, angle);
  std::printf("%s boss, the seam %.5f mm before the rim's contact\n", conical ? "conical" : "round", before_contact);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  const auto rim = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && std::abs(p.Z() - kTop) < 1e-6 && p.X() > 15.0;
  });
  const auto upright = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && p.X() < 15.0 && p.Z() > 4.0 && p.Z() < kTop - 1.0;
  });
  CHECK(rim.size() == 1);
  CHECK(upright.size() == 1);
  if (rim.size() != 1 || upright.size() != 1) {
    return;
  }
  Shapes given;
  TopExp::MapShapes(body, given);
  const std::vector<double> before = tolerances_of(given);
  const double              volume = port::volume_of(body);

  // The rim alone: right, and the body as it was.
  BRepFilletAPI_MakeFillet first(body);
  first.Add(kSize, rim[0]);
  const TopoDS_Shape rounded = port::built(first, "the rim");
  CHECK(port::valid(rounded));
  if (rounded.IsNull()) {
    return;
  }
  std::printf("  the rim: volume %.6f, wanted %.4f, tolerance %.7f; %d tolerances of the body changed\n",
              port::volume_of(rounded), wanted.rim, port::max_tolerance(rounded), changed_in(given, before));
  CHECK(std::abs(port::volume_of(rounded) - wanted.rim) <= 1e-3);
  CHECK(changed_in(given, before) == 0);
  const int copies = copies_told(first, given, rim);
  CHECK(copies > 0);

  // A chamfer of the rim on it, the other caller.
  BRepFilletAPI_MakeChamfer bevel(body);
  bevel.Add(kSize, rim[0]);
  const TopoDS_Shape bevelled = port::built(bevel, "the rim's chamfer");
  CHECK(port::valid(bevelled));
  if (!bevelled.IsNull()) {
    std::printf("  the rim chamfered: %d tolerances of the body changed\n", changed_in(given, before));
    CHECK(changed_in(given, before) == 0);
    copies_told(bevel, given, rim);
  }

  // Both edges on the same body: as on one of their own.
  const TopoDS_Shape both = port::rounded(body, {rim[0], upright[0]}, kSize);
  CHECK(port::valid(both));
  if (!both.IsNull()) {
    std::printf("  both edges after that: volume %.6f, wanted %.4f; %d tolerances of the body changed\n",
                port::volume_of(both), wanted.both, changed_in(given, before));
    CHECK(port::count_of(both, TopAbs_SOLID) == 1);
    CHECK(std::abs(port::volume_of(both) - wanted.both) <= 1e-3);
  }
  CHECK(changed_in(given, before) == 0);
  CHECK(port::valid(body));
  CHECK(std::abs(port::volume_of(body) - volume) <= 1e-9 * volume);
  // (The first result keeps its own.)
  CHECK(port::valid(rounded));
}

void test_the_rim_then_both_edges_on_one_body() {
  const Wanted round{10354.4177, 10363.7008};
  check_same_body(false, 10.0, 0.0073, round);
  check_same_body(false, 10.0, 0.0005, round);
}

void test_a_conical_boss() {
  check_same_body(true, 9.6, 0.00105, {10278.9503, 10287.7974});
}

} // namespace

MITCAD_PORT_TEST("8253", test_the_rim_then_both_edges_on_one_body);
MITCAD_PORT_TEST("8253", test_a_conical_boss);
