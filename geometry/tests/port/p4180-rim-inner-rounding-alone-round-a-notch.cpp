// SPDX-License-Identifier: MIT
// Port patch 4180: a hollow's rim whose inner edges alone are rounded, the
// rounding's contact on the rim's top running along the outline 0.1 from
// it (mitcad#4180, after mitcad#4043).
//
// The hollows of p4043: walls 0.2, the top removed, a notch on the outline
// (a cylinder of 0.24 from z = 0.5 up, the cavity kept 0.2 off it by a
// cylinder of 0.44 from z = 0.3 up). The rim's inner edges alone (the
// cavity's edges at the top, not the arcs about the notch) rounded 0.1: the
// top keeps a strip 0.1 wide along the outline, its inner edge the
// rounding's contact. The rounding itself was right, but the result was
// not valid: the face check intersects the wires of the top in its
// parameter plane, and OCCT's 2D curve intersector reported the contact
// (a B-spline of degree 13 along half the outline) and the outline as one
// segment, 0.1 apart all along. The polygons the intersector refines left
// the pair a zone of tangency (the outline's polygon still 0.13 off its
// curve after the last refinement), and such a zone was returned as a
// segment without looking at the curves. Now the curves of such a zone
// are sampled along it first; apart all along and on one side of each
// other, they neither touch nor cross there, and the zone is dropped.
//
// Tested on the intersector alone: the spline plate's outline in the plane
// gives no intersection with its offsets by 0.1, while an offset moved across
// it, meeting it, still gives one. The hollows' inner edges rounded alone,
// each one valid solid, are in p4043 (the stadium) and p4171 (the spline
// plate, the notch 1e-4 from the outline's closing point).

#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2dInt_GInter.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_OffsetCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <IntRes2d_Domain.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

// The spline plate of p3739 (its outline closing at (500, 0)).
occ::handle<Geom_BSplineCurve> outline_curve() {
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
  return new Geom_BSplineCurve(p, k, m, 3);
}

// The intersector alone on the outline's curve in the plane: its offsets by
// 0.1 to either side lie apart from it all along and give no intersection
// (before the patch, segments: the zones the outline's polygon left
// unresolved); the offset moved 0.2 across, which meets the outline, still
// gives one; the outline with itself still gives its points.
void test_outline_and_its_offsets_intersected() {
  const occ::handle<Geom_BSplineCurve> curve = outline_curve();
  NCollection_Array1<gp_Pnt2d>         poles(1, curve->NbPoles());
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    poles(i) = gp_Pnt2d(curve->Pole(i).X(), curve->Pole(i).Y());
  }
  const occ::handle<Geom2d_BSplineCurve> outline =
    new Geom2d_BSplineCurve(poles, curve->Knots(), curve->Multiplicities(), curve->Degree());
  const auto intersected = [&outline](const occ::handle<Geom2d_Curve>& other, const char* what) {
    const Geom2dAdaptor_Curve a(outline), b(other);
    const IntRes2d_Domain     da(outline->Value(outline->FirstParameter()), outline->FirstParameter(), 1e-10,
                                 outline->Value(outline->LastParameter()), outline->LastParameter(), 1e-10);
    const IntRes2d_Domain     db(other->Value(other->FirstParameter()), other->FirstParameter(), 1e-10,
                                 other->Value(other->LastParameter()), other->LastParameter(), 1e-10);
    Geom2dInt_GInter          inter(a, da, b, db, 1e-10, 1e-10);
    CHECK(inter.IsDone());
    const int points   = inter.IsDone() ? inter.NbPoints() : -1;
    const int segments = inter.IsDone() ? inter.NbSegments() : -1;
    std::printf("the outline and %s: %d points, %d segments\n", what, points, segments);
    return points + segments;
  };
  for (const double d : {0.1, -0.1}) {
    const occ::handle<Geom2d_OffsetCurve> offset = new Geom2d_OffsetCurve(outline, d);
    char                                  what[64];
    std::snprintf(what, sizeof(what), "its offset by %g", d);
    CHECK(intersected(offset, what) == 0);
  }
  occ::handle<Geom2d_Curve> moved = new Geom2d_OffsetCurve(outline, -0.1);
  moved = occ::down_cast<Geom2d_Curve>(moved->Translated(gp_Vec2d(0.0, -0.2)));
  CHECK(intersected(moved, "its offset by -0.1 moved 0.2 across") > 0);
  CHECK(intersected(occ::down_cast<Geom2d_Curve>(outline->Copy()), "itself") > 0);
}

} // namespace

MITCAD_PORT_TEST("4180", test_outline_and_its_offsets_intersected);
