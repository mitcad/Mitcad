// SPDX-License-Identifier: MIT
// Port patch 4044: the outline of a notched spline plate's top rounded with
// the notch at the closing point of the outline, narrower than the notch's
// reach (mitcad#4044, after mitcad#4037 and port patch 3739).
//
// The plate of p3739 (1 mm thick, its side the extrusion of a clamped closed
// cubic B-spline, closed but not periodic, its seam at the closing point
// (500, 0)) with a notch (a cylinder of 0.24, from z = 0.5 to 1) whose near
// side is 1e-4 along the rim from the closing point. Only the top's outline
// edge is rounded (its sliver from the closing point to the notch continues
// it tangentially), not the notch's edge.
//
// Patch 3739 carries the walk ending on the side's seam over the sliver to
// the notch wall's edge on the side. Below a radius of about 0.12 the contact
// on the top then lay inside the top, 0.02 short of the notch's top edge, and
// the corner at the notch's vertex was filled as one of more edges: at 0.05,
// 0.08 and 0.09 the fillet failed there. Now that contact is run on to the
// notch's top edge, the corner is the one-face corner on the notch's wall,
// the wall's edge on the side keeps its part below the rounding (the
// transition a walk's end gives it, the side taken FORWARD), and the seam is
// cut at the walk's own point on it, the contact running on from there to
// the wall's edge as the top's edge did.
//
// Each result is one valid solid with no more self-interferences than the
// notched plate itself (the notch floor's vertex 1e-4 from the seam, its
// tolerance 0.0019), and in boxes above the notch's floor it is the plate's
// rounding less the notch. Booleans of these bodies across the sliver of the
// side between the seam and the notch's wall are not reliable (the notched
// plate's own commons with boxes 2 and 1 across about the notch come out
// empty): the 6 mm box about the notch is compared where its common is not
// empty, and two boxes beside the notch, short of the closing point and past
// it, always.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BOPAlgo_ArgumentAnalyzer.hxx>
#include <BOPAlgo_CheckResult.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Map.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The plate (as p3172's and p3739's).
TopoDS_Shape plate() {
  const double knots[] = {0, 0.06880783975396905, 0.2516492871986325, 0.43449073464329596, 0.503298574397265,
                          0.59161088756643943, 0.75164928719863255, 0.91168768683082557, 1};
  const double poles[][2] = {{500, 2.6175130485686526e-17},
                             {497.57717286550189, 24.408742026855318},
                             {271.28641300038203, 141.15679919328019},
                             {-2.0187205634984714e-14, 52.830877387892812},
                             {-271.28641300038191, 141.15679919328022},
                             {-576.99031436478583, -16.562130973217403},
                             {-236.44921176585279, -84.621695498091256},
                             {-1.7661388911768267e-13, -126.35390207682782},
                             {236.44921176585305, -84.621695498091242},
                             {503.1096088675597, -31.327716109804115},
                             {500, 2.6175130485686526e-17}};
  const int                  nk = static_cast<int>(sizeof(knots) / sizeof(knots[0]));
  const int                  np = static_cast<int>(sizeof(poles) / sizeof(poles[0]));
  NCollection_Array1<double> k(1, nk);
  NCollection_Array1<int>    m(1, nk);
  for (int i = 1; i <= nk; ++i) {
    k(i) = knots[i - 1];
    m(i) = (i == 1 || i == nk) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> p(1, np);
  for (int i = 1; i <= np; ++i) {
    p(i) = gp_Pnt(poles[i - 1][0], poles[i - 1][1], 0.0);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(p, k, m, 3);
  const TopoDS_Edge                    edge  = BRepBuilderAPI_MakeEdge(curve).Edge();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

// The notch's axis: its centre on the outline 0.2401 (straight) from the
// closing point, its near side 1e-4 from it (p3739's second place).
const double kX = 499.9744369103895;
const double kY = 0.23873528949353512;

TopoDS_Shape notch() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kX, kY, 0.5), gp::DZ()), 0.24, 0.5).Shape();
}

// The top's outline edge: the edges at z = 1 longer than 100 mm.
std::vector<TopoDS_Edge> outline_at_top(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Edge> out;
  for (const TopoDS_Edge& edge :
       port::edges_where(shape, [](const gp_Pnt& mid) { return std::abs(mid.Z() - 1.0) < 1e-9; })) {
    GProp_GProps props;
    BRepGProp::LinearProperties(edge, props);
    if (props.Mass() > 100.0) {
      out.push_back(edge);
    }
  }
  return out;
}

// The rounding as MitCad builds it (geometry/src/dressup.cpp): the contours
// stopped where the given edges turn, carried across notches.
TopoDS_Shape rounded(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet                               fillet(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  fillet.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (fillet.Contour(edge) == 0) {
      fillet.Add(r, edge);
    }
  }
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

// The number of self-interferences the boolean's checker finds in a shape.
int self_interferences(const TopoDS_Shape& shape) {
  BOPAlgo_ArgumentAnalyzer analyzer;
  analyzer.SetShape1(shape);
  analyzer.SelfInterMode() = true;
  analyzer.Perform();
  int n = 0;
  for (NCollection_List<BOPAlgo_CheckResult>::Iterator it(analyzer.GetCheckResult()); it.More(); it.Next()) {
    if (it.Value().GetCheckStatus() == BOPAlgo_SelfIntersect) {
      ++n;
    }
  }
  return n;
}

// The volume of a shape in the box from (x, y, 0.55), dx by dy by 1 (above
// the notch's floor); negative where the common is empty.
double volume_in_box(const TopoDS_Shape& shape, double x, double y, double dx, double dy) {
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(x, y, 0.55), dx, dy, 1.0).Shape();
  const TopoDS_Shape part = BRepAlgoAPI_Common(shape, box).Shape();
  return port::count_of(part, TopAbs_SOLID) == 0 ? -1.0 : port::volume_of(part);
}

void test_outline_rounded_narrower_than_the_notch_at_the_closing_point() {
  const TopoDS_Shape flat    = plate();
  const TopoDS_Shape notched = BRepAlgoAPI_Cut(flat, notch()).Shape();
  const int          own     = self_interferences(notched);
  std::printf("the notched plate: %d self-interferences\n", own);
  const std::vector<TopoDS_Edge> outline = outline_at_top(notched);
  const std::vector<TopoDS_Edge> plain   = outline_at_top(flat);
  CHECK(outline.size() == 1 && plain.size() == 1);
  if (outline.size() != 1 || plain.size() != 1) {
    return;
  }
  struct Box {
    const char* name;
    double      x, y, dx, dy;
    bool        required;
  };
  const Box boxes[] = {{"6 mm about the notch", kX - 3.0, kY - 3.0, 6.0, 6.0, false},
                       {"beside the notch short of the closing point", kX - 2.0, kY - 1.0, 2.0, 2.0, true},
                       {"over the rim past the closing point", kX - 1.0, kY - 2.2, 1.9, 1.9, true}};
  for (const double r : {0.05, 0.08, 0.09, 0.1, 0.12, 0.15, 0.2, 0.28}) {
    const TopoDS_Shape result = rounded(notched, outline, r);
    const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
    std::printf("rounded %g: %s\n", r, ok ? "one valid solid" : "not one valid solid");
    CHECK(ok);
    if (!ok) {
      continue;
    }
    const int si = self_interferences(result);
    std::printf("  %d self-interferences\n", si);
    CHECK(si <= own);
    const TopoDS_Shape reference = rounded(flat, plain, r);
    CHECK(port::valid(reference));
    if (reference.IsNull()) {
      continue;
    }
    const TopoDS_Shape less = BRepAlgoAPI_Cut(reference, notch()).Shape();
    for (const Box& b : boxes) {
      const double v  = volume_in_box(result, b.x, b.y, b.dx, b.dy);
      const double vr = volume_in_box(less, b.x, b.y, b.dx, b.dy);
      std::printf("  box %s: %.9f, the plate's rounding less the notch %.9f\n", b.name, v, vr);
      if (b.required) {
        CHECK(v > 0.0 && vr > 0.0);
      }
      if (v > 0.0 && vr > 0.0) {
        CHECK(std::abs(v - vr) < 1e-5);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("4044", test_outline_rounded_narrower_than_the_notch_at_the_closing_point);
