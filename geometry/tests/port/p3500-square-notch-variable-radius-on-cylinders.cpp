// SPDX-License-Identifier: MIT
// Port patch 3500: a square notch centred on a cylinder's top rim, rounded
// with a variable radius, R at each contour's ends and 2 R at its middle
// (mitcad#3500, follow-up of mitcad#3425).
//
// The side walls of the notch are shorter than the radius. The walk of a
// wall's rounding started 0.0019 of the edge from the reflex vertex, on a
// wall of 0.056 within the walk's tolerance of the face's edge, and dragged
// at once: the thin cylinder failed. And past the reflex vertex the walk
// runs on along the guide a hundredth of its length past the three radii
// the corner prolongs it by, where the solution was held at its bound: the
// sections there were no solutions, and the contact curves came out 0.07
// (0.0177 for the notch alone) off their surfaces at the corners.
//
// The laws are MitCad's (dressup.cpp, add_variable): the rim is one contour
// of two edges split at the seam, its law over the contour's abscissa from
// its first vertex, R at its ends and 2 R at its middle, given to each edge
// at its ends and at the middle where that falls on it; each notch edge is a
// contour of its own. Each result is one valid solid within 1e-4, taking the
// volume of the OCCT lab's case 3500-variable-square-notch-cylinders. The
// whole loops rounded with 2 R past the rim also need port patch 3383,
// before this one in the chain (the rim's walk past its ends).

#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Law_BSpline.hxx>
#include <Law_Interpolate.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

// A cylinder of radius `rc` and height `h` with a square notch of side 2 w,
// `depth` deep, centred on the top's rim at +y.
TopoDS_Shape notched_cylinder(double rc, double h, double w, double depth) {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(rc, h).Shape();
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeBox(gp_Pnt(-w, rc - w, h - depth), 2.0 * w, 2.0 * w, depth + 1.0).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(cylinder, notch).Shape();
  CHECK(port::valid(body));
  return body;
}

// MitCad's law over a contour of length `length`: R at both ends, M at the
// middle, the clamped interpolation dressup.cpp's RadiusLaw makes.
occ::handle<Law_BSpline> contour_law(double length, double r, double m) {
  occ::handle<NCollection_HArray1<double>> values     = new NCollection_HArray1<double>(1, 3);
  occ::handle<NCollection_HArray1<double>> parameters = new NCollection_HArray1<double>(1, 3);
  const double                             at[3]      = {0.0, 0.5 * length, length};
  const double                             radii[3]   = {r, m, r};
  for (int i = 0; i < 3; ++i) {
    parameters->SetValue(i + 1, at[i]);
    values->SetValue(i + 1, radii[i]);
  }
  Law_Interpolate interpolation(values, parameters, false, Precision::Confusion());
  interpolation.Load(0.0, 0.0);
  interpolation.Perform();
  CHECK(interpolation.IsDone());
  return interpolation.Curve();
}

// The volume the rounding of the top's edges takes away (the notch's three
// edges, and the rim with `rim`), or -1 when it is not one valid solid within
// 1e-4 with `faces` faces.
double taken_by_rounding(const TopoDS_Shape& body, double h, double w, double r, double m, bool rim, int faces) {
  const std::vector<TopoDS_Edge> top =
    port::edges_where(body, [h](const gp_Pnt& p) { return std::abs(p.Z() - h) < 1e-9; });
  BRepFilletAPI_MakeFillet fillet(body);
  for (const TopoDS_Edge& edge : top) {
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    const bool   notch = std::abs(a.X()) <= w + 1e-9 && std::abs(b.X()) <= w + 1e-9 && a.Y() > 0.0 && b.Y() > 0.0;
    if (notch) {
      NCollection_Array1<gp_Pnt2d> law(1, 3);
      law(1) = gp_Pnt2d(0.0, r);
      law(2) = gp_Pnt2d(0.5, m);
      law(3) = gp_Pnt2d(1.0, r);
      fillet.Add(law, edge);
    }
  }
  if (rim) {
    for (const TopoDS_Edge& edge : top) {
      const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
      const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge));
      if (std::abs(a.X()) <= w + 1e-9 && std::abs(b.X()) <= w + 1e-9 && a.Y() > 0.0 && b.Y() > 0.0) {
        continue;
      }
      if (fillet.Contour(edge) != 0) {
        continue;
      }
      // As add_variable: the contour first, then each edge's radii.
      fillet.Add(r, edge);
      const int                      ic     = fillet.Contour(edge);
      const double                   length = fillet.Length(ic);
      const occ::handle<Law_BSpline> law    = contour_law(length, r, m);
      for (int j = 1; j <= fillet.NbEdges(ic); ++j) {
        const TopoDS_Edge& piece = fillet.Edge(ic, j);
        double             s0    = fillet.Abscissa(ic, TopExp::FirstVertex(piece));
        double             s1    = fillet.Abscissa(ic, TopExp::LastVertex(piece));
        if (s0 > s1) {
          std::swap(s0, s1);
        }
        std::vector<gp_Pnt2d> points{{0.0, law->Value(s0)}};
        if (0.5 * length > s0 + Precision::Confusion() && 0.5 * length < s1 - Precision::Confusion()) {
          points.emplace_back((0.5 * length - s0) / (s1 - s0), m);
        }
        points.emplace_back(1.0, law->Value(s1));
        NCollection_Array1<gp_Pnt2d> radii(1, static_cast<int>(points.size()));
        for (std::size_t k = 0; k < points.size(); ++k) {
          radii(static_cast<int>(k) + 1) = points[k];
        }
        fillet.SetRadius(radii, ic, j);
      }
    }
  }
  const TopoDS_Shape result = port::built(fillet, "fillet");
  if (result.IsNull() || !port::valid(result) || port::count_of(result, TopAbs_SOLID) != 1
      || port::count_of(result, TopAbs_FACE) != faces || port::max_tolerance(result) > 1e-4) {
    std::printf("rounded %.2f to %.2f (rim %d): not one valid solid of %d faces within 1e-4\n", r, m, int(rim), faces);
    return -1.0;
  }
  const double taken = port::volume_of(body) - port::volume_of(result);
  std::printf("rounded %.2f to %.2f (rim %d): took %.10f\n", r, m, int(rim), taken);
  return taken;
}

void check_taken(double taken, double expected) {
  CHECK(taken > 0.0);
  CHECK(std::abs(taken - expected) <= 1e-5 * expected);
}

// The thin cylinder (1 by 1000, notch 0.12, side walls 0.056): the side
// walls' walks started within the walk's tolerance of the reflex vertex and
// dragged; the whole loop with 0.05 to 0.07 failed.
void test_thin_cylinder_loop() {
  const TopoDS_Shape body = notched_cylinder(0.5, 1000.0, 0.06, 0.5);
  check_taken(taken_by_rounding(body, 1000.0, 0.06, 0.05, 0.07, true, 12), 0.0025212773);
}

// Its notch's three edges with the stress corpus' 0.07 to 0.14: the side
// walls' roundings past the rim, as before failed.
void test_thin_cylinder_notch() {
  const TopoDS_Shape body = notched_cylinder(0.5, 1000.0, 0.06, 0.5);
  check_taken(taken_by_rounding(body, 1000.0, 0.06, 0.07, 0.14, false, 10), 0.00063853683);
}

// The cylinder of 3 by 4 (notch 0.36, side walls 0.169), the notch's three
// edges with 0.21 to 0.42: one valid solid already, but with its corners'
// tolerances at 0.0177, the walk past the reflex vertex held at its bound.
void test_cylinder_notch_within_tolerance() {
  const TopoDS_Shape body = notched_cylinder(1.5, 4.0, 0.18, 1.5);
  check_taken(taken_by_rounding(body, 4.0, 0.18, 0.21, 0.42, false, 10), 0.017240447);
}

// The stress corpus' items: the thin cylinder's whole loop with 0.07 to
// 0.14 and the 3 by 4 cylinder's with 0.21 to 0.42, the side walls'
// roundings past the rim cut off by the rim's (with port patch 3383 before
// this one: the rim's walk past its ends).
void test_thin_cylinder_loop_past_the_rim() {
  const TopoDS_Shape body = notched_cylinder(0.5, 1000.0, 0.06, 0.5);
  check_taken(taken_by_rounding(body, 1000.0, 0.06, 0.07, 0.14, true, 12), 0.0079225739);
}

void test_cylinder_loop_past_the_rim() {
  const TopoDS_Shape body = notched_cylinder(1.5, 4.0, 0.18, 1.5);
  check_taken(taken_by_rounding(body, 4.0, 0.18, 0.21, 0.42, true, 12), 0.21391826);
}

} // namespace

MITCAD_PORT_TEST("3500", test_thin_cylinder_loop);
MITCAD_PORT_TEST("3500", test_thin_cylinder_notch);
MITCAD_PORT_TEST("3500", test_cylinder_notch_within_tolerance);
MITCAD_PORT_TEST("3500", test_thin_cylinder_loop_past_the_rim);
MITCAD_PORT_TEST("3500", test_cylinder_loop_past_the_rim);
