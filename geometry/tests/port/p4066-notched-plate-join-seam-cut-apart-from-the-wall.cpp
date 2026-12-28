// SPDX-License-Identifier: MIT
// Port patch 4066: booleans across the corner of a notched spline plate's
// top rounded or chamfered with the notch at the closing point of its
// outline (mitcad#4066, after port patches 3739 and 4044).
//
// The plate of p3739 (1 mm thick, its side the extrusion of a clamped closed
// cubic B-spline, closed but not periodic, its seam at the closing point
// (500, 0)) with a notch (a cylinder of 0.24, from z = 0.5 to 1) whose near
// side is 1e-4 along the rim from the closing point. Two dressups: the top's
// outline alone rounded 0.28 (wider than p4044's) and the whole top loop
// chamfered 0.4 across, 0.2 down (p3739's). Each is joined over the notch
// (port patch 2970, across the side's seam since 3739), and the joined piece's
// contact on the side crosses the seam 1e-4 before its end on the notch wall's
// edge.
//
// Patch 3739 cut the seam at that end: the seam and the wall's edge ended at
// one vertex whose tolerance (1.8e-4) took the seam, the strip of the side
// between them (1e-4 wide, from the notch's floor up to the dressup) was
// pinched there, and the commons with a box 6 mm across about the notch from
// z = 0.55 or 0.6 came out empty. Now the seam is cut at the contact's own
// crossing, the contact runs on to the wall's edge as a short edge closing
// the strip, and both points, with the two contacts through them, take
// their own measured tolerances: two vertices that do not interfere.
//
// Each result is one valid solid with no more self-interferences than the
// notched plate itself (the notch floor's vertex 1e-4 from the seam, its
// tolerance 0.0019), the seam and the wall's edge end at two vertices on the
// contact's height, and its commons with the box 6 mm across about the notch
// from z = 0.55, 0.6 and 0.75 are made and are the plate's dressup less the
// notch to 1e-5. (The notched plate's own commons with boxes 2 and 1 mm
// across about the notch come out empty: those are not compared.)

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
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_Map.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The plate (as p3172's, p3739's and p4044's).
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
// closing point, its near side 1e-4 from it.
const double kX = 499.9744369103895;
const double kY = 0.23873528949353512;

TopoDS_Shape notch() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kX, kY, 0.5), gp::DZ()), 0.24, 0.5).Shape();
}

std::vector<TopoDS_Edge> edges_at(const TopoDS_Shape& shape, double h) {
  return port::edges_where(shape, [h](const gp_Pnt& mid) { return std::abs(mid.Z() - h) < 1e-9; });
}

// The top's outline edge: the edges at z = 1 longer than 100 mm.
std::vector<TopoDS_Edge> outline_at_top(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Edge> out;
  for (const TopoDS_Edge& edge : edges_at(shape, 1.0)) {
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

// The chamfer as MitCad builds it: d1 on `face`, d2 on the edges' other
// faces, contours stopped where the edges turn, tangent edges taken.
TopoDS_Shape chamfered(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, const TopoDS_Face& face,
                       double d1, double d2) {
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  chamfer.StopChainsAtTurns(given);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(d1, d2, edge, face);
    }
  }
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

// The vertices within 2e-4 of the closing point's line (x and y) at height
// z (to 1e-3): the seam's cut and the end on the notch wall's edge.
std::vector<TopoDS_Vertex> vertices_at_the_closing_point(const TopoDS_Shape& shape, double z) {
  std::vector<TopoDS_Vertex> out;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const TopoDS_Vertex v = TopoDS::Vertex(vertices(i));
    const gp_Pnt        p = BRep_Tool::Pnt(v);
    if (std::hypot(p.X() - 500.0, p.Y()) < 2e-4 && std::abs(p.Z() - z) < 1e-3) {
      out.push_back(v);
    }
  }
  return out;
}

// The volume of a shape in the box 6 across about the notch from height z,
// 1 high; negative where the common is empty.
double volume_in_box(const TopoDS_Shape& shape, double z) {
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(kX - 3.0, kY - 3.0, z), 6.0, 6.0, 1.0).Shape();
  const TopoDS_Shape part = BRepAlgoAPI_Common(shape, box).Shape();
  return port::count_of(part, TopAbs_SOLID) == 0 ? -1.0 : port::volume_of(part);
}

// The heights the boxes about the notch start at.
const double kFrom[] = {0.55, 0.6, 0.75};

// The plate's dressup less the notch: its volumes in those boxes.
struct Reference {
  double volumes[sizeof(kFrom) / sizeof(kFrom[0])] = {};
  bool   made                                      = false;
};

Reference less_the_notch(const TopoDS_Shape& plain) {
  Reference reference;
  CHECK(port::valid(plain));
  if (plain.IsNull()) {
    return reference;
  }
  const TopoDS_Shape less = BRepAlgoAPI_Cut(plain, notch()).Shape();
  for (std::size_t i = 0; i < sizeof(kFrom) / sizeof(kFrom[0]); ++i) {
    reference.volumes[i] = volume_in_box(less, kFrom[i]);
    CHECK(reference.volumes[i] > 0.0);
  }
  reference.made = true;
  return reference;
}

// One dressup: the result against the plate's dressup less the notch;
// contact: the height of the dressup's contact on the side.
void check_dressup(const char* what, const TopoDS_Shape& result, const Reference& reference, double contact,
                   int own) {
  const bool ok = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("%s: %s\n", what, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  if (!ok || !reference.made) {
    return;
  }
  const int si = self_interferences(result);
  std::printf("  %d self-interferences\n", si);
  CHECK(si <= own);
  // The seam's cut and the end on the wall's edge: two vertices, their
  // tolerances apart.
  const std::vector<TopoDS_Vertex> ends = vertices_at_the_closing_point(result, contact);
  std::printf("  %d vertices at the closing point on the contact's height\n", static_cast<int>(ends.size()));
  CHECK(ends.size() == 2);
  if (ends.size() == 2) {
    const double d = BRep_Tool::Pnt(ends[0]).Distance(BRep_Tool::Pnt(ends[1]));
    const double t = BRep_Tool::Tolerance(ends[0]) + BRep_Tool::Tolerance(ends[1]);
    std::printf("  %.3g apart, tolerances %.3g and %.3g\n", d, BRep_Tool::Tolerance(ends[0]),
                BRep_Tool::Tolerance(ends[1]));
    CHECK(t < d);
  }
  for (std::size_t i = 0; i < sizeof(kFrom) / sizeof(kFrom[0]); ++i) {
    const double v  = volume_in_box(result, kFrom[i]);
    const double vr = reference.volumes[i];
    std::printf("  box 6 from z = %g: %.9f, the plate's dressup less the notch %.9f\n", kFrom[i], v, vr);
    CHECK(v > 0.0);
    CHECK(std::abs(v - vr) < 1e-5);
  }
}

void test_join_across_the_seam_cut_apart_from_the_notch_wall() {
  const TopoDS_Shape flat    = plate();
  const TopoDS_Shape notched = BRepAlgoAPI_Cut(flat, notch()).Shape();
  const int          own     = self_interferences(notched);
  std::printf("the notched plate: %d self-interferences\n", own);
  const std::vector<TopoDS_Edge> outline = outline_at_top(notched);
  const std::vector<TopoDS_Edge> plain   = outline_at_top(flat);
  const std::vector<TopoDS_Edge> loop    = edges_at(notched, 1.0);
  const TopoDS_Face              top     = face_at(notched, 1.0);
  const TopoDS_Face              flatTop = face_at(flat, 1.0);
  CHECK(outline.size() == 1 && plain.size() == 1 && loop.size() == 3 && !top.IsNull() && !flatTop.IsNull());
  if (outline.size() != 1 || plain.size() != 1 || loop.size() != 3 || top.IsNull() || flatTop.IsNull()) {
    return;
  }
  // (The plain plate's outline is its whole top loop: one reference for both
  // roundings.)
  const Reference plain_rounded = less_the_notch(rounded(flat, plain, 0.28));
  check_dressup("the outline rounded 0.28", rounded(notched, outline, 0.28), plain_rounded, 0.72, own);
  check_dressup("the top loop chamfered 0.4 across, 0.2 down", chamfered(notched, loop, top, 0.4, 0.2),
                less_the_notch(chamfered(flat, plain, flatTop, 0.4, 0.2)), 0.8, own);
}

} // namespace

MITCAD_PORT_TEST("4066", test_join_across_the_seam_cut_apart_from_the_notch_wall);
