// SPDX-License-Identifier: MIT
// Port patch 7857 (mitcad#7857): a loop on a closed face comes back to the point
// it left from when the two lie within their vertex's tolerance on the face
// there, not only within the surface's resolution.
//
// The spline plate of p4923, 1 mm thick, its side one face with the seam at
// (500, 0), has a notch (a cylinder of 0.24 from z = 0.5 up) that ends 9.8e-5 mm
// beside the seam. A box round the notch, from z = 0.55, cuts the strip between
// the two, and its sides end in one vertex on the box's bottom, 6.6e-5 mm wide at
// a box of 2.6: they lie 9.1e-8 apart in the side's parameter, whose resolution
// is taken where the outline runs fastest, 2.6 times as fast as at the seam. The
// strip's loop did not close, went on along the seam into the next one, and the
// common of plate and box was empty.
//
// The second geometry is an elliptic plate, whose outline runs slowest at its
// seam; there a notch 0.01 mm from the seam, whose strip ends in two vertices, is
// the case on the other side.
//
// The volumes of the plain plates are integrated from the outline and the notch's
// circle, without a boolean.

#include <cmath>
#include <cstdio>
#include <vector>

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
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The plate (as p3172's, p3739's and p4923's).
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

// The notch's axis 9.8e-5 and 1.8e-5 mm of the outline from the seam.
const double kX  = 499.97443718225014;
const double kY  = 0.23873292279060757;
const double kX2 = 499.97444631152314;
const double kY2 = 0.2386534453952397;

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

// The volume a box d across about (x, y), from z = 0.55 up, has of a body;
// negative where the common is not one valid solid.
double volume_in_box(const TopoDS_Shape& shape, double d, double x = kX, double y = kY) {
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(x - d / 2.0, y - d / 2.0, 0.55), d, d, 1.0).Shape();
  const TopoDS_Shape part = BRepAlgoAPI_Common(shape, box).Shape();
  return port::count_of(part, TopAbs_SOLID) == 1 && port::valid(part) ? port::volume_of(part) : -1.0;
}

void test_plate_notched_beside_its_seam_in_boxes() {
  const TopoDS_Shape notched    = BRepAlgoAPI_Cut(plate(), notch(kX, kY)).Shape();
  const double       boxes[][2] = {{0.6, 0.040154}, {2.6, 1.459011}, {4.0, 3.481617}};
  CHECK(port::valid(notched));
  for (const auto& box : boxes) {
    const double held = volume_in_box(notched, box[0]);
    std::printf("plate, box %g: %.6f of %.6f\n", box[0], held, box[1]);
    CHECK(std::abs(held - box[1]) < 1.0e-5);
  }
}

// The outline chamfered. What the box holds is the chamfered plate's own part,
// without a notch, less what the notch takes from it: the same in every box, as
// it lies in the smallest.
void test_chamfered_plate_notched_beside_its_seam_in_boxes() {
  const TopoDS_Shape flat = plate();
  const TopoDS_Shape ref  = chamfered_outline(flat);
  CHECK(!ref.IsNull() && port::valid(ref));
  if (ref.IsNull()) {
    return;
  }
  const double taken = volume_in_box(ref, 2.0) - volume_in_box(BRepAlgoAPI_Cut(ref, notch(kX, kY)).Shape(), 2.0);
  const double places[][2] = {{kX, kY}, {kX2, kY2}};
  for (const auto& place : places) {
    const TopoDS_Shape part = chamfered_outline(BRepAlgoAPI_Cut(flat, notch(place[0], place[1])).Shape());
    CHECK(!part.IsNull() && port::valid(part));
    if (part.IsNull()) {
      continue;
    }
    for (const double d : {2.6, 8.0, 12.0}) {
      const double whole = volume_in_box(ref, d);
      const double held  = volume_in_box(part, d);
      std::printf("chamfered, notch at y = %.6f, box %g: %.6f of %.6f\n", place[1], d, held, whole - taken);
      CHECK(whole > 0.0);
      CHECK(std::abs(held - (whole - taken)) < 1.0e-5);
    }
  }
}

// An elliptic plate of 500 x 100, its seam at (500, 0): u runs at 100 mm there and
// at 500 at most.
void test_elliptic_plate_notched_beside_its_seam_in_boxes() {
  const TopoDS_Edge  edge  = BRepBuilderAPI_MakeEdge(gp_Elips(gp::XOY(), 500.0, 100.0)).Edge();
  const TopoDS_Face  face  = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  const TopoDS_Shape whole = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
  // the notch's end from the seam, the volumes in boxes of 0.6 and 2.6
  const double cases[][3] = {{1.8e-5, 0.040121, 1.462766}, {1.0e-2, 0.040115, 1.462651}};
  for (const auto& one : cases) {
    const double       u       = one[0] / 100.0;
    const double       x       = 500.0 * std::cos(u) - 0.00024;
    const double       y       = 100.0 * std::sin(u) + std::sqrt(0.24 * 0.24 - 0.00024 * 0.00024);
    const TopoDS_Shape notched = BRepAlgoAPI_Cut(whole, notch(x, y)).Shape();
    CHECK(port::valid(notched));
    const double small = volume_in_box(notched, 0.6, x, y);
    const double large = volume_in_box(notched, 2.6, x, y);
    std::printf("ellipse, notch %g from the seam: %.6f of %.6f, %.6f of %.6f\n", one[0], small, one[1], large, one[2]);
    CHECK(std::abs(small - one[1]) < 1.0e-5);
    CHECK(std::abs(large - one[2]) < 1.0e-5);
  }
}

} // namespace

MITCAD_PORT_TEST("7857", test_plate_notched_beside_its_seam_in_boxes);
MITCAD_PORT_TEST("7857", test_chamfered_plate_notched_beside_its_seam_in_boxes);
MITCAD_PORT_TEST("7857", test_elliptic_plate_notched_beside_its_seam_in_boxes);
