// SPDX-License-Identifier: MIT
// Port patch 4171: a hollow's rim rounded on both its edges with half its
// width each (a full round, port patch 4043), the rim wrapping round a notch
// 1e-4 along it from the outline's closing point (the stress corpus' S8631;
// mitcad#4171, after mitcad#4043 and mitcad#4044).
//
// The spline plate of p3739 and p4044 (its side the extrusion of a clamped
// closed cubic B-spline, closed but not periodic, its seam at the closing
// point (500, 0)), a notch (a cylinder of 0.24 from z = 0.5 up) whose near
// side is 1e-4 along the rim from the closing point, hollowed to walls of
// 0.2 with the top removed: by hand as p4043 (the notched plate less the
// outline offset 0.2 inward from z = 0.2 up, less a cylinder of 0.44 about
// the notch's axis from z = 0.3 up), and as S8631 makes it, by the offset
// (a thick solid by join, the top removed). The rim's outer chain (the
// outline) and its inner edges are rounded 0.1 each.
//
// Patch 3739 splits the outer rounding's end piece back from the seam's
// crossing, so its two SurfData on the rim's top meet 0.6 mm short of the
// notch, inside one SurfData of the inner rounding: neither lay along the
// other's, no ride was found and the blends' check for crossings threw (the
// hand-built hollow; with the notch away the junctions agree). On the offset
// hollow the inner rounding is one SurfData, cut back by its corners past
// the outer one's ends. Now the one rounding's SurfData are split at the
// other's junctions and it rides on the other.
//
// Each result is one valid solid with no more self-interferences than the
// hollow itself; along the rim, 1.5 and 10 mm from the notch on both sides
// of it, it is the un-notched hollow rounded on both loops (to 1e-5 in
// boxes 0.8 across above the notch's floor); by the notch (p4044's two boxes,
// which do not cut across the 1e-4 sliver of the side) the hand-built
// hollow's result is its walls less what each rounding alone takes, and the
// offset hollow's result is the hand-built one's (to 1e-5).
//
// The time (mitcad#4269): a full round of the rim follows both its loops,
// each over 2 m long at a radius of 0.1, and takes far longer than rounding
// one loop; so does the self-interference check of a full-rounded rim. The
// two cases therefore run as one test that builds each body and each
// rounding once (the plate, the hand-built hollow, the un-notched hollow's
// full round and its volumes along the rim, the hand-built hollow's full
// round), where they had built the shared ones for each case and the
// hand-built hollow's full round twice, taking 270 to 300 s of the 300 s
// limit. What is left (three full rounds, two of them checked for
// self-interferences) is inherent to the reported case: its ctest has a
// limit of 600 s (geometry/CMakeLists.txt), and each step prints its time.

#include <algorithm>
#include <cmath>
#include <cstddef>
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
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The notch's axis: its centre on the outline 0.2401 (straight) from the
// closing point, its near side 1e-4 from it (as p4044's).
const double kX = 499.9744369103895;
const double kY = 0.23873528949353512;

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

bool one_valid_solid(const char* what, const TopoDS_Shape& result) {
  const bool ok = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("%s: %s\n", what, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  return ok;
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

// The volume of a shape in the box from (x0, y0, 0.55), dx by dy by 1 (above
// the notch's floor); 0 where the common is empty.
double volume_in_box(const TopoDS_Shape& shape, double x0, double y0, double dx, double dy) {
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, 0.55), dx, dy, 1.0).Shape();
  const TopoDS_Shape part = BRepAlgoAPI_Common(shape, box).Shape();
  return port::count_of(part, TopAbs_SOLID) == 0 ? 0.0 : port::volume_of(part);
}

// The boxes by the notch. Booleans of these bodies across the 1e-4 sliver of
// the side between the seam and the notch's wall come out empty (the
// hollow's own too, as the notched plate's in p4044): p4044's two boxes,
// beside the notch short of the side and over the rim short of the closing
// point, cross it not.
struct Box {
  const char* name;
  double      x0, y0, dx, dy;
};
const Box kNotchBoxes[] = {{"beside the notch", kX - 2.0, kY - 1.0, 2.0, 2.0},
                           {"over the rim short of the closing point", kX - 1.0, kY - 2.2, 1.9, 1.9}};

// The spline plate's outline (closing at (500, 0)).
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

// The outline's point |d| from the closing point (straight; the outline
// about straight there): past it (y > 0) for d > 0, short of it for d < 0.
gp_Pnt outline_point(const occ::handle<Geom_BSplineCurve>& curve, double d) {
  double       lo = d > 0.0 ? 0.0 : 1.0;
  double       hi = d > 0.0 ? 0.05 : 0.95;
  const double r  = std::abs(d);
  for (int i = 0; i < 200; ++i) {
    const double u = 0.5 * (lo + hi);
    const gp_Pnt p = curve->Value(u);
    if (std::hypot(p.X() - 500.0, p.Y()) < r) {
      lo = u;
    } else {
      hi = u;
    }
  }
  return curve->Value(0.5 * (lo + hi));
}

// The outline offset 0.2 inward, as a face at z = 0 (as p4043's).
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
      BRepClass_FaceClassifier inside(outline, c->Value(0.5 * (f + l)), 1e-7);
      if (inside.State() == TopAbs_IN) {
        return BRepBuilderAPI_MakeFace(TopoDS::Wire(w.Current()), true).Face();
      }
    }
  }
  return TopoDS_Face();
}

// The face of a shape lying at z = 1 (the top).
TopoDS_Face top_face(const TopoDS_Shape& shape) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - 1.0) < 1e-6 && std::abs(z1 - 1.0) < 1e-6) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// The boxes along the rim: their distances from the notch.
const double kAlong[] = {-10.0, -1.5, 1.5, 10.0};

// What both cases use, each built once (mitcad#4269).
struct Bodies {
  occ::handle<Geom_BSplineCurve> curve;
  TopoDS_Shape                   outline_top; // the outline's edge at z = 1
  TopoDS_Shape                   notched;     // the notched plate
  TopoDS_Shape                   hollow;      // by hand
  TopoDS_Shape                   full;        // the un-notched hollow rounded on both loops
  double                         full_along[sizeof(kAlong) / sizeof(kAlong[0])] = {}; // its volumes along the rim
  TopoDS_Shape                   hand; // the hand-built hollow's rim rounded on both chains (by the first case)
  double hand_by_notch[sizeof(kNotchBoxes) / sizeof(kNotchBoxes[0])] = {}; // its volumes by the notch
};

// The top's edges (at z = 1) of a hollow, not those about the notch: those
// on the outline (outer) and the cavity's (inner).
void rim_edges(const Bodies& b, const TopoDS_Shape& hollow, std::vector<TopoDS_Edge>& outer,
               std::vector<TopoDS_Edge>& inner) {
  outer.clear();
  inner.clear();
  for (const TopoDS_Edge& edge :
       port::edges_where(hollow, [](const gp_Pnt& mid) { return std::abs(mid.Z() - 1.0) < 1e-6; })) {
    Bnd_Box box;
    BRepBndLib::Add(edge, box);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z1 - z0 > 1e-2) {
      continue;
    }
    const double size = std::max(x1 - x0, y1 - y0);
    if (size < 2.0 && std::hypot(0.5 * (x0 + x1) - kX, 0.5 * (y0 + y1) - kY) < 0.6) {
      continue; // an arc about the notch, or the sliver from the closing point to it
    }
    BRepExtrema_DistShapeShape dist(edge, b.outline_top);
    if (!dist.IsDone()) {
      continue;
    }
    if (dist.Value() < 1e-6) {
      outer.push_back(edge);
    } else if (dist.Value() > 0.1) {
      inner.push_back(edge);
    }
  }
}

bool make_bodies(Bodies& b) {
  b.curve                  = outline_curve();
  const TopoDS_Edge  edge  = BRepBuilderAPI_MakeEdge(b.curve).Edge();
  const TopoDS_Face  face  = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  const TopoDS_Shape plate = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
  const TopoDS_Face  inner = inner_outline(face);
  CHECK(!inner.IsNull());
  if (inner.IsNull()) {
    return false;
  }
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0.0, 0.0, 0.2));
  const TopoDS_Shape cavity =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_Transform(inner, up, true).Shape(), gp_Vec(0.0, 0.0, 0.8)).Shape();
  gp_Trsf top;
  top.SetTranslation(gp_Vec(0.0, 0.0, 1.0));
  b.outline_top = BRepBuilderAPI_Transform(edge, top, true).Shape();
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kX, kY, 0.5), gp::DZ()), 0.24, 0.5).Shape();
  const TopoDS_Shape walls_of_notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kX, kY, 0.3), gp::DZ()), 0.44, 0.7).Shape();
  b.notched = BRepAlgoAPI_Cut(plate, notch).Shape();
  b.hollow  = BRepAlgoAPI_Cut(b.notched, BRepAlgoAPI_Cut(cavity, walls_of_notch).Shape()).Shape();
  if (!one_valid_solid("the hollow by hand", b.hollow)) {
    return false;
  }
  // The un-notched hollow rounded on both loops: the rim's full round.
  const TopoDS_Shape       full_hollow = BRepAlgoAPI_Cut(plate, cavity).Shape();
  std::vector<TopoDS_Edge> outer, inner_edges;
  rim_edges(b, full_hollow, outer, inner_edges);
  outer.insert(outer.end(), inner_edges.begin(), inner_edges.end());
  b.full = rounded(full_hollow, outer, 0.1);
  if (!one_valid_solid("the un-notched hollow's rim rounded 0.1 on both loops", b.full)) {
    return false;
  }
  for (std::size_t i = 0; i < sizeof(kAlong) / sizeof(kAlong[0]); ++i) {
    const gp_Pnt p  = outline_point(b.curve, 0.2401 + kAlong[i]);
    b.full_along[i] = volume_in_box(b.full, p.X() - 0.4, p.Y() - 0.4, 0.8, 0.8);
  }
  return true;
}

// The result along the rim, 1.5 and 10 mm from the notch on both sides of
// it: the un-notched hollow's full round.
void check_along_the_rim(const char* what, const Bodies& b, const TopoDS_Shape& result) {
  for (std::size_t i = 0; i < sizeof(kAlong) / sizeof(kAlong[0]); ++i) {
    const gp_Pnt p  = outline_point(b.curve, 0.2401 + kAlong[i]);
    const double v  = volume_in_box(result, p.X() - 0.4, p.Y() - 0.4, 0.8, 0.8);
    const double vf = b.full_along[i];
    std::printf("%s, box 0.8 %+g along the rim: %.9f, the full round %.9f\n", what, kAlong[i], v, vf);
    CHECK(v > 0.0);
    CHECK(std::abs(v - vf) < 1e-5);
  }
}

// The rim's outer chain and inner edges of a hollow rounded 0.1: one valid
// solid, no more self-interferences than the hollow, the full round along
// the rim. Null on a failure.
TopoDS_Shape rim_rounded(const char* what, const Bodies& b, const TopoDS_Shape& hollow,
                         std::vector<TopoDS_Edge>& outer, std::vector<TopoDS_Edge>& inner) {
  rim_edges(b, hollow, outer, inner);
  std::printf("%s: %d outer and %d inner edges\n", what, static_cast<int>(outer.size()),
              static_cast<int>(inner.size()));
  CHECK(!outer.empty() && !inner.empty());
  std::vector<TopoDS_Edge> both = outer;
  both.insert(both.end(), inner.begin(), inner.end());
  const TopoDS_Shape result = rounded(hollow, both, 0.1);
  char               label[160];
  std::snprintf(label, sizeof(label), "%s: the rim rounded 0.1 on both chains", what);
  if (!one_valid_solid(label, result)) {
    return TopoDS_Shape();
  }
  const int own = self_interferences(hollow);
  const int now = self_interferences(result);
  std::printf("%s: %d self-interferences, the hollow %d\n", what, now, own);
  CHECK(now <= own);
  check_along_the_rim(what, b, result);
  return result;
}

// The hand-built hollow: its full round (kept in b.hand for the offset
// hollow's case) is its walls less what each rounding alone takes by the
// notch.
void rim_full_round_by_hand(Bodies& b) {
  std::vector<TopoDS_Edge> outer, inner;
  b.hand = rim_rounded("the hollow by hand", b, b.hollow, outer, inner);
  if (b.hand.IsNull()) {
    return;
  }
  for (std::size_t i = 0; i < sizeof(kNotchBoxes) / sizeof(kNotchBoxes[0]); ++i) {
    const Box& x       = kNotchBoxes[i];
    b.hand_by_notch[i] = volume_in_box(b.hand, x.x0, x.y0, x.dx, x.dy);
  }
  // About the notch: the walls less what each rounding alone takes.
  const TopoDS_Shape out = rounded(b.hollow, outer, 0.1);
  const TopoDS_Shape in  = rounded(b.hollow, inner, 0.1);
  CHECK(!out.IsNull() && !in.IsNull());
  if (out.IsNull() || in.IsNull()) {
    return;
  }
  for (std::size_t i = 0; i < sizeof(kNotchBoxes) / sizeof(kNotchBoxes[0]); ++i) {
    const Box&   x  = kNotchBoxes[i];
    const double v  = b.hand_by_notch[i];
    const double vp = volume_in_box(out, x.x0, x.y0, x.dx, x.dy) + volume_in_box(in, x.x0, x.y0, x.dx, x.dy)
                      - volume_in_box(b.hollow, x.x0, x.y0, x.dx, x.dy);
    std::printf("the hollow by hand, box %s: %.9f, the walls less each rounding's take %.9f\n", x.name, v, vp);
    CHECK(v > 0.0);
    CHECK(std::abs(v - vp) < 1e-5);
  }
}

// The hollow by the offset: its full round is the hand-built hollow's by the
// notch (b.hand, from rim_full_round_by_hand).
void rim_full_round_offset(const Bodies& b) {
  const TopoDS_Face top = top_face(b.notched);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> removed;
  removed.Append(top);
  BRepOffsetAPI_MakeThickSolid maker;
  maker.MakeThickSolidByJoin(b.notched, removed, -0.2, 1e-7, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  CHECK(maker.IsDone());
  if (!maker.IsDone() || !one_valid_solid("the hollow by the offset", maker.Shape())) {
    return;
  }
  const TopoDS_Shape       hollow = maker.Shape();
  std::vector<TopoDS_Edge> outer, inner;
  const TopoDS_Shape       result = rim_rounded("the hollow by the offset", b, hollow, outer, inner);
  if (result.IsNull()) {
    return;
  }
  // About the notch: the hand-built hollow's rounding (its failure is the
  // first case's).
  if (b.hand.IsNull()) {
    std::printf("the hollow by the offset: the hand-built hollow's full round failed, no comparison by the notch\n");
    return;
  }
  for (std::size_t i = 0; i < sizeof(kNotchBoxes) / sizeof(kNotchBoxes[0]); ++i) {
    const Box&   x  = kNotchBoxes[i];
    const double v  = volume_in_box(result, x.x0, x.y0, x.dx, x.dy);
    const double vh = b.hand_by_notch[i];
    std::printf("the hollow by the offset, box %s: %.9f, by hand %.9f\n", x.name, v, vh);
    CHECK(v > 0.0);
    CHECK(std::abs(v - vh) < 1e-5);
  }
}

// Both hollows in one test, sharing the bodies and the hand-built hollow's
// full round (mitcad#4269); each step runs guarded, prints its time and
// keeps the test's name in front of its own, so that MITCAD_TEST_ONLY with
// the test's name runs them all.
void test_rim_full_round_at_the_closing_point() {
  Bodies b;
  bool   made = false;
  test::guarded("test_rim_full_round_at_the_closing_point: the bodies", [&] { made = make_bodies(b); });
  if (!made) {
    return;
  }
  test::guarded("test_rim_full_round_at_the_closing_point: the hollow by hand", [&] { rim_full_round_by_hand(b); });
  test::guarded("test_rim_full_round_at_the_closing_point: the hollow by the offset",
                [&] { rim_full_round_offset(b); });
}

} // namespace

MITCAD_PORT_TEST("4171", test_rim_full_round_at_the_closing_point);
