// SPDX-License-Identifier: MIT
// Port patch 3443: a spline plate whose top, removed by a thick solid, has a
// notch beside the closing point of its outline (mitcad#3443, after
// mitcad#3172).
//
// The plate: 1 mm thick, its outline the clamped cubic B-spline MitCad's
// sketch solver makes of the closed fitted spline through (500, 0),
// (379, 75.7), (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7), (0, -110),
// (329, -65.7) (the poles and knots of p2979 and p3172), closing at (500, 0),
// where the prism's side has its seam: a closed B-spline that is not
// periodic. A notch (a cylinder of 0.24, from z = 0.5 to 1) is centred on the
// outline 0.24 along it from the closing point, so that its near side is
// 0.0001 from it (the stress corpus' place). Hollowed with walls 0.2 inward,
// sharp joins, the top removed.
//
// The offset of the notch's floor (z = 0.3) cuts the side's offset all
// round, a closed section from the side's seam back to it. The section's
// crossings with the offsets of the notch's walls lie at y = -0.171 and
// 0.602, and the side offset's seam point (y = -0.020) between them: the
// arc over the floor runs across the curve's origin. Three faults, each
// hiding the next:
//
// 1. The image of the floor's edge on the side was trimmed between its
//    crossings by parameter, the rest of the section round the whole plate
//    (TrimEdge; port patch 2050 handles such an arc on a periodic curve
//    only). It is now trimmed over the floor's edge, in two pieces meeting
//    at the seam's point.
// 2. The loops of the side's offset dropped those two pieces (0.15 and
//    0.63 mm, 7e-5 and 3e-4 of the side's parameter) as of no size
//    (BRepAlgo_Loop::CutEdge measured them in the face's parameters only).
// 3. The floor's and the side's offsets, intersected again once their
//    faces were built (BRepOffset_Inter3d::ConnexIntByArc), found one of
//    the pieces again and stored a copy: the faces were rebuilt with the
//    copy on one and the original on the other, and the shell did not close.
//
// Now the result is one valid solid, and in boxes round the outline (at the
// notch, at each fitted point, on the floor) it is the walls built by hand:
// the notched plate less the cavity, the outline offset 0.2 inward from
// z = 0.2 up, less the notch's walls (a cylinder of 0.44 about its axis from
// z = 0.3 up). The plate's own volume integrates poorly, a small piece of it
// well.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The plate's outline (as p2979's): end multiplicities 4, inner ones 1.
TopoDS_Face outline_face() {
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
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
}

// The notch's axis: 0.24 along the outline from the closing point, its near
// side 0.0001 from it (the stress corpus' place).
const double kNotchX = 499.97443718225014;
const double kNotchY = 0.23873292279060757;

TopoDS_Shape notch() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kNotchX, kNotchY, 0.5), gp::DZ()), 0.24, 0.5).Shape();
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

// The outline offset 0.2 inward, as a face at z = 0: the offset whose wire
// lies inside the outline (a point of it classified on the outline's face).
TopoDS_Face inner_outline(const TopoDS_Face& outline) {
  for (const double d : {-0.2, 0.2}) {
    BRepOffsetAPI_MakeOffset offset(outline, GeomAbs_Arc);
    offset.Perform(d);
    if (!offset.IsDone()) {
      continue;
    }
    for (TopExp_Explorer w(offset.Shape(), TopAbs_WIRE); w.More(); w.Next()) {
      TopExp_Explorer e(w.Current(), TopAbs_EDGE);
      if (!e.More()) {
        continue;
      }
      double                        f = 0.0, l = 0.0;
      const occ::handle<Geom_Curve> c = BRep_Tool::Curve(TopoDS::Edge(e.Current()), f, l);
      if (c.IsNull()) {
        continue;
      }
      const gp_Pnt             mid = c->Value(0.5 * (f + l));
      BRepClass_FaceClassifier inside(outline, mid, 1e-7);
      if (inside.State() == TopAbs_IN) {
        return BRepBuilderAPI_MakeFace(TopoDS::Wire(w.Current()), true).Face();
      }
    }
  }
  return TopoDS_Face();
}

// The volume of a boolean's result, the boolean checked: one that fails
// gives no shape, whose volume of 0 would pass for no difference.
double volume_checked(BRepAlgoAPI_BooleanOperation& op, TopoDS_Shape* result = nullptr) {
  const bool done = op.IsDone() && !op.HasErrors();
  CHECK(done);
  if (done && result != nullptr) {
    *result = op.Shape();
  }
  return done ? port::volume_of(op.Shape()) : 1e300;
}

// What of a and b inside the box 10 by 10 about (x, y), from z = -0.5 up 2,
// lies in one and not the other: both at most 1e-6. The two volumes within
// 1e-3 only: the walls by hand come from the offset of the outline as a
// wire, a curve fitted within its own tolerance, and a layer thinner than
// the faces' tolerances is no difference to the cut (at (-500, 0) the
// volumes lie 9.4e-5 apart, about 1e-5 mm over the wall there).
void check_same_near(const char* what, const TopoDS_Shape& a, const TopoDS_Shape& b, double x, double y) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(x - 5.0, y - 5.0, -0.5), 10.0, 10.0, 2.0).Shape();
  TopoDS_Shape       pa, pb;
  BRepAlgoAPI_Common in_a(a, box), in_b(b, box);
  const double       va = volume_checked(in_a, &pa);
  const double       vb = volume_checked(in_b, &pb);
  if (pa.IsNull() || pb.IsNull()) {
    std::printf("%s: no common part with the box\n", what);
    return;
  }
  BRepAlgoAPI_Cut a_less_b(pa, pb), b_less_a(pb, pa);
  const double    ab = volume_checked(a_less_b);
  const double    ba = volume_checked(b_less_a);
  std::printf("%s: %.9f here, %.9f by hand, differences %.3g and %.3g\n", what, va, vb, ab, ba);
  CHECK(va > 1.0);
  CHECK(std::abs(va - vb) < 1e-3);
  CHECK(std::abs(ab) < 1e-6 && std::abs(ba) < 1e-6);
}

void test_plate_hollowed_with_the_notch_beside_the_seam() {
  const TopoDS_Face  outline = outline_face();
  const TopoDS_Shape plate   = BRepPrimAPI_MakePrism(outline, gp_Vec(0.0, 0.0, 1.0)).Shape();
  const TopoDS_Shape body    = BRepAlgoAPI_Cut(plate, notch()).Shape();
  const TopoDS_Face  top     = face_at(body, 1.0);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> removed;
  removed.Append(top);
  BRepOffsetAPI_MakeThickSolid maker;
  maker.MakeThickSolidByJoin(body, removed, -0.2, 1e-7, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  if (!maker.IsDone()) {
    std::printf("the thick solid failed\n");
    CHECK(maker.IsDone());
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  const bool         one    = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("hollowed plate: %s\n", one ? "one valid solid" : "not one valid solid");
  CHECK(one);
  if (!one) {
    return;
  }
  // The walls by hand.
  const TopoDS_Face inner = inner_outline(outline);
  CHECK(!inner.IsNull());
  if (inner.IsNull()) {
    return;
  }
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0.0, 0.0, 0.2));
  const TopoDS_Shape inner_up = BRepBuilderAPI_Transform(inner, up, true).Shape();
  const TopoDS_Shape cavity0  = BRepPrimAPI_MakePrism(inner_up, gp_Vec(0.0, 0.0, 0.8)).Shape();
  const TopoDS_Shape walls_of_notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kNotchX, kNotchY, 0.3), gp::DZ()), 0.44, 0.7).Shape();
  const TopoDS_Shape cavity = BRepAlgoAPI_Cut(cavity0, walls_of_notch).Shape();
  const TopoDS_Shape walls  = BRepAlgoAPI_Cut(body, cavity).Shape();
  check_same_near("at the notch", result, walls, 500.0, 0.0);
  check_same_near("at the far end", result, walls, -500.0, 0.0);
  check_same_near("on the floor", result, walls, 0.0, 0.0);
}

} // namespace

MITCAD_PORT_TEST("3443", test_plate_hollowed_with_the_notch_beside_the_seam);
