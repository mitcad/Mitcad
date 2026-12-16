// SPDX-License-Identifier: MIT
// Port patch 4923: a notched spline plate's top outline alone chamfered
// with the notch's near side a sliver along the rim from the closing point
// of its outline (mitcad#4923, the stress corpus' item S7922, after port
// patches 3739, 4044, 4066 and 4292).
//
// The plate of p3739 (1 mm thick, its side the extrusion of a clamped closed
// cubic B-spline, closed but not periodic, its seam at the closing point
// (500, 0)) with a notch (a cylinder of 0.24, from z = 0.5 to 1) at the
// centres of MitCad's cli tests of S7922 (its top edge 1.76e-5 along the rim
// from the seam) and S7772 (9.8e-5). The top's outline alone (not the
// notch's edge) chamfered 0.4 across the top and 0.2 down the side, as
// MitCad's Chamfer builds it.
//
// The chamfer is joined over the notch (port patch 2970, 3426 for chamfers).
// Of the join's tries, the one from the far end of the outline restarts the
// walk at the near end of the whole piece, 2100 mm round the loop, and its
// guide took 49 samples of that spine, 43.8 mm apart: where the outline turns
// tightly beside the closing point the guide strayed 0.2 mm into the top, and
// the walk met a section whose contact on the side touches it at the rim
// (BlendFunc_Corde::TangentOnS, thrown with the notch at S7922's place and
// failing the whole chamfer; at S7772's place the same try failed quietly and
// the join from the other end built). Now A's spine is sampled as densely as
// the forty sizes of B's piece are.
//
// Each result is one valid solid with no more self-interferences than the
// notched plate itself (the notch floor's vertex near the seam), and its
// commons with boxes 6, 2 and 1 mm across about the notch at S7772's place
// from z = 0.55 (above the notch's floor) are the plate's chamfer less the
// notch at S7772's place to 1e-5 (at S7922's place that reference's own
// boolean is off; the notch 8e-5 further on takes off the same volume above
// its floor). At S7772's place only the 6 mm box is compared: the notched
// plate's own commons with the smaller boxes come out empty there.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BOPAlgo_ArgumentAnalyzer.hxx>
#include <BOPAlgo_CheckResult.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Map.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The plate (as p3172's, p3739's, p4044's and p4066's).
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

// The notch's axis at the centres of MitCad's cli tests: S7922's (the
// notch's top edge 1.76e-5 along the rim from the closing point) and
// S7772's.
const double kX2  = 499.97444631152314;
const double kY2  = 0.2386534453952397;
const double kX10 = 499.97443718225014;
const double kY10 = 0.23873292279060757;

TopoDS_Shape notch(double x, double y) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, 0.5), gp::DZ()), 0.24, 0.5).Shape();
}

// The top's outline edge: the edges at z = 1 longer than 100 mm (its sliver
// to the notch continues it tangentially and joins the contour).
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

TopoDS_Face face_at(const TopoDS_Shape& shape, double h) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    double  x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    BRepBndLib::Add(f.Current(), box);
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - h) < 1e-6 && std::abs(z1 - h) < 1e-6) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// The chamfer as MitCad builds it (geometry/src/dressup.cpp, bevel): d1 on
// the top, d2 on the side, contours stopped where the edges turn, tangent
// edges taken.
TopoDS_Shape chamfered_outline(const TopoDS_Shape& body) {
  const std::vector<TopoDS_Edge> edges = outline_at_top(body);
  const TopoDS_Face              top   = face_at(body, 1.0);
  if (edges.size() != 1 || top.IsNull()) {
    std::printf("  no outline edge or top face\n");
    return TopoDS_Shape();
  }
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  given.Add(edges.front());
  chamfer.StopChainsAtTurns(given);
  chamfer.SetTangentEdges(true);
  chamfer.Add(0.4, 0.2, edges.front(), top);
  return port::built(chamfer, "chamfer");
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

// The volume of a shape in the box d across about the notch at S7772's
// place, from z = 0.55, 1 high; negative where the common is empty.
double volume_in_box(const TopoDS_Shape& shape, double d) {
  const TopoDS_Shape box =
      BRepPrimAPI_MakeBox(gp_Pnt(kX10 - d / 2.0, kY10 - d / 2.0, 0.55), d, d, 1.0).Shape();
  const TopoDS_Shape part = BRepAlgoAPI_Common(shape, box).Shape();
  return port::count_of(part, TopAbs_SOLID) == 0 ? -1.0 : port::volume_of(part);
}

void check_place(const char* what, double x, double y, const std::vector<double>& boxes, const TopoDS_Shape& flat,
                 const TopoDS_Shape& less) {
  const TopoDS_Shape notched = BRepAlgoAPI_Cut(flat, notch(x, y)).Shape();
  const int          own     = self_interferences(notched);
  const TopoDS_Shape result  = chamfered_outline(notched);
  const bool         ok      = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("%s: %s\n", what, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  if (!ok) {
    return;
  }
  const int si = self_interferences(result);
  std::printf("  %d self-interferences (the notched plate %d)\n", si, own);
  CHECK(si <= own);
  for (const double d : boxes) {
    const double v  = volume_in_box(result, d);
    const double vr = volume_in_box(less, d);
    std::printf("  box %g from z = 0.55: %.9f, the plate's chamfer less the notch %.9f\n", d, v, vr);
    CHECK(v > 0.0 && vr > 0.0);
    CHECK(std::abs(v - vr) < 1e-5);
  }
}

void test_outline_chamfered_with_the_notch_a_sliver_from_the_closing_point() {
  const TopoDS_Shape flat = plate();
  const TopoDS_Shape ref  = chamfered_outline(flat);
  CHECK(!ref.IsNull() && port::valid(ref));
  if (ref.IsNull()) {
    return;
  }
  const TopoDS_Shape less = BRepAlgoAPI_Cut(ref, notch(kX10, kY10)).Shape();
  CHECK(port::valid(less));
  check_place("the outline chamfered 0.4 across, 0.2 down, the notch at S7922's place", kX2, kY2, {6.0, 2.0, 1.0},
              flat, less);
  check_place("the same, the notch at S7772's place", kX10, kY10, {6.0}, flat, less);
}

} // namespace

MITCAD_PORT_TEST("4923", test_outline_chamfered_with_the_notch_a_sliver_from_the_closing_point);
