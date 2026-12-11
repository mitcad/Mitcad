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
// Each result is one valid solid. Near the notch (boxes 2 and 3 across
// about its axis, above its floor) it is the walls less what the inner
// rounding takes as the full round less the outer rounding's take gives it
// (p4043's identity, to 1e-5; for the stadium in the whole too); along the
// spline plate's rim (boxes 0.8 across 1.5 and 10 mm from the notch) it is
// the un-notched hollow's inner loop rounded 0.1, to 1e-5. With the notch
// 1e-4 from the outline's closing point a box about the notch shares no
// solid with the hollow itself in OCCT's common (the 1e-4 sliver of the
// side), so there the identity is checked in port patch 4171's two boxes
// beside the notch, which do not cross the sliver; the full round there
// needs patch 4171 (mitcad#4230). And the intersector alone:
// the top's two curves of the result give no intersection, nor the
// outline's curve in the plane with its offsets by 0.1, while an offset
// moved across it, meeting it, still gives one.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2dInt_GInter.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_OffsetCurve.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <IntRes2d_Domain.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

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

// A box from (x0, y0, 0.55), dx by dy by 1 (above the notch's floor).
struct Box {
  const char* name;
  double      x0, y0, dx, dy;
};

// The volume of a shape in a box; 0 where the common is empty.
double volume_in_box(const TopoDS_Shape& shape, const Box& b) {
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(b.x0, b.y0, 0.55), b.dx, b.dy, 1.0).Shape();
  const TopoDS_Shape part = BRepAlgoAPI_Common(shape, box).Shape();
  return port::count_of(part, TopAbs_SOLID) == 0 ? 0.0 : port::volume_of(part);
}

// The volume of a shape in the box d across about (x, y).
double volume_in_box(const TopoDS_Shape& shape, double x, double y, double d) {
  return volume_in_box(shape, Box{"", x - 0.5 * d, y - 0.5 * d, d, d});
}

// The boxes near the notch at (x, y): 2 and 3 across about its axis; with
// the notch 1e-4 from the outline's closing point (`by_the_seam`), where a
// box about the notch shares no solid with the hollow itself in OCCT's
// common (the 1e-4 sliver of the side between the seam and the notch's
// wall), patch 4171's two boxes, which do not cross the sliver: beside the
// notch short of the side, and over the rim short of the closing point.
std::vector<Box> notch_boxes(double x, double y, bool by_the_seam) {
  if (by_the_seam) {
    return {{"beside the notch", x - 2.0, y - 1.0, 2.0, 2.0},
            {"over the rim short of the closing point", x - 1.0, y - 2.2, 1.9, 1.9}};
  }
  return {{"2 about the notch", x - 1.0, y - 1.0, 2.0, 2.0}, {"3 about the notch", x - 1.5, y - 1.5, 3.0, 3.0}};
}

// The edges of a shape at z = 1.
std::vector<TopoDS_Edge> top_edges(const TopoDS_Shape& shape) {
  return port::edges_where(shape, [](const gp_Pnt& mid) { return std::abs(mid.Z() - 1.0) < 1e-9; });
}

// The top's edges (at z = 1) of the hollow, not those about the notch at
// (x, y): those on the outline (outer, `on_outline` true) and the cavity's.
void rim_edges(const TopoDS_Shape& hollow, double x, double y,
               const std::function<bool(const TopoDS_Edge&)>& on_outline,
               std::vector<TopoDS_Edge>& outer, std::vector<TopoDS_Edge>& inner) {
  outer.clear();
  inner.clear();
  for (const TopoDS_Edge& edge : top_edges(hollow)) {
    Bnd_Box box;
    BRepBndLib::Add(edge, box);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z1 - z0 > 1e-3) {
      continue;
    }
    const double size = std::max(x1 - x0, y1 - y0);
    if (size < 2.0 && std::hypot(0.5 * (x0 + x1) - x, 0.5 * (y0 + y1) - y) < 0.6) {
      continue; // an arc about the notch
    }
    (on_outline(edge) ? outer : inner).push_back(edge);
  }
}

// The faces of a shape lying in the plane z = 1.
std::vector<TopoDS_Face> faces_at_the_top(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - 1.0) < 1e-4 && std::abs(z1 - 1.0) < 1e-4) {
      faces.push_back(TopoDS::Face(f.Current()));
    }
  }
  return faces;
}

// The intersector alone, as the face check runs it (tolerance 1e-10): every
// two edges of different wires of the top's faces, apart in 3D by more than
// 1e-3, give no intersection in the face's parameter plane. Returns how
// many such pairs were intersected.
int top_wires_apart(const char* what, const TopoDS_Shape& result) {
  int pairs = 0;
  for (const TopoDS_Face& face : faces_at_the_top(result)) {
    std::vector<std::vector<TopoDS_Edge>> wires;
    for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
      wires.emplace_back();
      for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next()) {
        wires.back().push_back(TopoDS::Edge(e.Current()));
      }
    }
    for (std::size_t i = 0; i < wires.size(); ++i) {
      for (std::size_t j = i + 1; j < wires.size(); ++j) {
        for (const TopoDS_Edge& a : wires[i]) {
          for (const TopoDS_Edge& b : wires[j]) {
            BRepExtrema_DistShapeShape dist(a, b);
            if (!dist.IsDone() || dist.Value() < 1e-3) {
              continue;
            }
            double                          fa = 0.0, la = 0.0, fb = 0.0, lb = 0.0;
            const occ::handle<Geom2d_Curve> ca = BRep_Tool::CurveOnSurface(a, face, fa, la);
            const occ::handle<Geom2d_Curve> cb = BRep_Tool::CurveOnSurface(b, face, fb, lb);
            if (ca.IsNull() || cb.IsNull()) {
              continue;
            }
            const Geom2dAdaptor_Curve aa(ca), ab(cb);
            const IntRes2d_Domain     da(ca->Value(fa), fa, 1e-10, ca->Value(la), la, 1e-10);
            const IntRes2d_Domain     db(cb->Value(fb), fb, 1e-10, cb->Value(lb), lb, 1e-10);
            Geom2dInt_GInter          inter(aa, da, ab, db, 1e-10, 1e-10);
            ++pairs;
            const bool none = inter.IsDone() && inter.NbPoints() == 0 && inter.NbSegments() == 0;
            if (!none) {
              std::printf("%s: two curves of the top %.6f apart intersect (%d points, %d segments)\n", what,
                          dist.Value(), inter.IsDone() ? inter.NbPoints() : -1,
                          inter.IsDone() ? inter.NbSegments() : -1);
            }
            CHECK(none);
          }
        }
      }
    }
  }
  return pairs;
}

// The hollow's inner edges alone rounded 0.1: one valid solid, and in the
// boxes near the notch the walls less the inner rounding's take, as the full
// round less the outer one's take gives it. Returns the result (null on a
// failure).
TopoDS_Shape inner_rounded(const char* what, const TopoDS_Shape& hollow, const std::vector<TopoDS_Edge>& outer,
                           const std::vector<TopoDS_Edge>& inner, const std::vector<Box>& boxes, bool whole) {
  const TopoDS_Shape result = rounded(hollow, inner, 0.1);
  char               label[128];
  std::snprintf(label, sizeof(label), "%s: the rim's inner edges alone rounded 0.1", what);
  if (!one_valid_solid(label, result)) {
    return TopoDS_Shape();
  }
  std::printf("%s: %d pairs of the top's curves apart\n", what, top_wires_apart(what, result));
  std::vector<TopoDS_Edge> both = outer;
  both.insert(both.end(), inner.begin(), inner.end());
  const TopoDS_Shape out  = rounded(hollow, outer, 0.1);
  const TopoDS_Shape full = rounded(hollow, both, 0.1);
  CHECK(!out.IsNull() && !full.IsNull());
  if (out.IsNull() || full.IsNull()) {
    return result;
  }
  for (const Box& b : boxes) {
    const double v  = volume_in_box(result, b);
    const double vp = volume_in_box(full, b) - volume_in_box(out, b) + volume_in_box(hollow, b);
    std::printf("%s, box %s: %.9f, the walls less the inner rounding's take %.9f\n", what, b.name, v, vp);
    CHECK(v > 0.0);
    CHECK(std::abs(v - vp) < 1e-5);
  }
  if (whole) {
    const double v  = port::volume_of(result);
    const double vp = port::volume_of(full) - port::volume_of(out) + port::volume_of(hollow);
    std::printf("%s, the whole: %.9f, the walls less the inner rounding's take %.9f\n", what, v, vp);
    CHECK(std::abs(v - vp) < 1e-5);
  }
  return result;
}

// A stadium (straight runs of 20 along x from 0, half circles of radius r)
// from z = z0 up h, its faces made one.
TopoDS_Shape stadium(double r, double z0, double h) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, -r, z0), 20.0, 2.0 * r, h).Shape();
  const TopoDS_Shape c1  = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, z0), gp::DZ()), r, h).Shape();
  const TopoDS_Shape c2  = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20.0, 0.0, z0), gp::DZ()), r, h).Shape();
  const TopoDS_Shape all = BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(box, c1).Shape(), c2).Shape();
  ShapeUpgrade_UnifySameDomain unify(all, true, true, false);
  unify.Build();
  return unify.Shape();
}

void test_stadium_rim_inner_rounding_alone() {
  const TopoDS_Shape plate  = stadium(5.0, 0.0, 1.0);
  const TopoDS_Shape cavity = stadium(4.8, 0.2, 1.0);
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10.0, -5.0, 0.5), gp::DZ()), 0.24, 1.0).Shape();
  const TopoDS_Shape walls_of_notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10.0, -5.0, 0.3), gp::DZ()), 0.44, 1.0).Shape();
  const TopoDS_Shape hollow = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(plate, notch).Shape(),
                                              BRepAlgoAPI_Cut(cavity, walls_of_notch).Shape())
                                .Shape();
  if (!one_valid_solid("the stadium's walls", hollow)) {
    return;
  }
  // (On the outline: 5 from the stadium's axis, the cavity's edges 4.8.)
  const auto on_outline = [](const TopoDS_Edge& edge) {
    double                        f = 0.0, l = 0.0;
    const occ::handle<Geom_Curve> c   = BRep_Tool::Curve(edge, f, l);
    const gp_Pnt                  mid = c->Value(0.5 * (f + l));
    const double                  ax  = std::min(20.0, std::max(0.0, mid.X()));
    return std::hypot(mid.X() - ax, mid.Y()) > 4.9;
  };
  std::vector<TopoDS_Edge> outer, inner;
  rim_edges(hollow, 10.0, -5.0, on_outline, outer, inner);
  CHECK(outer.size() == 5 && inner.size() == 5);
  inner_rounded("the stadium", hollow, outer, inner, notch_boxes(10.0, -5.0, false), true);
}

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

// The outline offset 0.2 inward, as a face at z = 0 (as p3443's).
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

void test_spline_plate_rim_inner_rounding_alone() {
  const occ::handle<Geom_BSplineCurve> curve = outline_curve();
  const TopoDS_Edge                    edge  = BRepBuilderAPI_MakeEdge(curve).Edge();
  const TopoDS_Face  outline = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  const TopoDS_Shape plate   = BRepPrimAPI_MakePrism(outline, gp_Vec(0.0, 0.0, 1.0)).Shape();
  const TopoDS_Face  inner   = inner_outline(outline);
  CHECK(!inner.IsNull());
  if (inner.IsNull()) {
    return;
  }
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0.0, 0.0, 0.2));
  const TopoDS_Shape cavity = BRepPrimAPI_MakePrism(BRepBuilderAPI_Transform(inner, up, true).Shape(),
                                                    gp_Vec(0.0, 0.0, 0.8))
                                .Shape();
  // (On the outline: the top's outline edge, translated to z = 1.)
  gp_Trsf top;
  top.SetTranslation(gp_Vec(0.0, 0.0, 1.0));
  const TopoDS_Shape outline_top = BRepBuilderAPI_Transform(edge, top, true).Shape();
  const auto         on_outline  = [&outline_top](const TopoDS_Edge& e) {
    BRepExtrema_DistShapeShape dist(e, outline_top);
    return dist.IsDone() && dist.Value() < 1e-6;
  };
  // The un-notched hollow's inner loop rounded 0.1: the reference along the rim.
  const TopoDS_Shape       full_hollow = BRepAlgoAPI_Cut(plate, cavity).Shape();
  std::vector<TopoDS_Edge> full_outer, full_inner;
  rim_edges(full_hollow, 0.0, 0.0, on_outline, full_outer, full_inner);
  const TopoDS_Shape full = rounded(full_hollow, full_inner, 0.1);
  if (!one_valid_solid("the un-notched hollow's inner loop rounded 0.1", full)) {
    return;
  }
  // The outline's point at the length s along it from the closing point
  // (short of it for s < 0).
  const GeomAdaptor_Curve adaptor(curve);
  const auto              along = [&](double s) {
    GCPnts_AbscissaPoint at(adaptor, s, s < 0.0 ? curve->LastParameter() : curve->FirstParameter());
    return curve->Value(at.Parameter());
  };
  // (0.2401: the notch's edge 1e-4 past the closing point.)
  for (const double place : {0.2401, 3.0, 20.0}) {
    const gp_Pnt       c     = along(place);
    const TopoDS_Shape notch =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(c.X(), c.Y(), 0.5), gp::DZ()), 0.24, 0.5).Shape();
    const TopoDS_Shape walls_of_notch =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(c.X(), c.Y(), 0.3), gp::DZ()), 0.44, 0.7).Shape();
    const TopoDS_Shape hollow = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(plate, notch).Shape(),
                                                BRepAlgoAPI_Cut(cavity, walls_of_notch).Shape())
                                  .Shape();
    char what[96];
    std::snprintf(what, sizeof(what), "the notch %g from the closing point", place);
    if (!one_valid_solid(what, hollow)) {
      continue;
    }
    std::vector<TopoDS_Edge> outer, inner_edges;
    rim_edges(hollow, c.X(), c.Y(), on_outline, outer, inner_edges);
    CHECK(!outer.empty() && !inner_edges.empty());
    const TopoDS_Shape result =
      inner_rounded(what, hollow, outer, inner_edges, notch_boxes(c.X(), c.Y(), place < 1.0), false);
    if (result.IsNull()) {
      continue;
    }
    for (const double s : {-10.0, -1.5, 1.5, 10.0}) {
      if (std::abs(place + s) < 0.5) {
        continue;
      }
      const gp_Pnt b  = along(place + s);
      const double v  = volume_in_box(result, b.X(), b.Y(), 0.8);
      const double vf = volume_in_box(full, b.X(), b.Y(), 0.8);
      std::printf("%s, box 0.8 %+g along the rim: %.9f, the un-notched inner loop's rounding %.9f\n", what, s, v,
                  vf);
      CHECK(v > 0.0);
      CHECK(std::abs(v - vf) < 1e-5);
    }
  }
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
MITCAD_PORT_TEST("4180", test_stadium_rim_inner_rounding_alone);
MITCAD_PORT_TEST("4180", test_spline_plate_rim_inner_rounding_alone);
