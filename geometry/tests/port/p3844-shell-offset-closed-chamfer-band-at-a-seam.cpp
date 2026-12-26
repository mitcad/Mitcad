// SPDX-License-Identifier: MIT
// Port patch 3844: the inward offset of a spline extrusion whose single top
// edge is chamfered, the chamfer band one closed face with its seam at the
// side's seam (mitcad#3844, after mitcad#3725).
//
// MitCad's closed Shell takes the body's offset inside by the wall (Skin,
// sharp joins, without the complete intersection) out of the body. The
// band is a B-spline surface closed round the extrusion but not periodic.
// BRepOffset_Tool::EnLargeFace gave its enlarged offset two boundary edges
// in place of its seam (it drops a face's closedness in a direction that is
// not periodic whenever lengths are asked for, also their default, though a
// closed surface is never extended across its closure), and every section
// crossing the seam got a vertex on each of the two, about 1e-4 apart: the
// side's section with the band was lost in the boolean's post treatment,
// the band's section with the top ran open between its two vertices, and
// the offset failed (no result). Now the enlarged face keeps its seam
// (within the gap the extension leaves, at most 0.001) and each section is
// one closed edge.
//
// Each offset is now one closed valid shell of four faces (the side, the
// band, the bottom and the top), every face lying the wall from the body's
// faces.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_HArray1.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The planar face whose middle lies at height z.
TopoDS_Face planar_face_at(const TopoDS_Shape& shape, double z) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      continue;
    }
    double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    const gp_Pnt middle = BRep_Tool::Surface(face)->Value(0.5 * (u1 + u2), 0.5 * (v1 + v2));
    if (std::abs(middle.Z() - z) < 1e-6) {
      return face;
    }
  }
  return TopoDS_Face();
}

// The offset by `wall` (negative: inside) with sharp joins, as MitCad's
// closed Shell takes it; a null shape when it fails.
TopoDS_Shape offset_inside(const TopoDS_Shape& body, double wall, bool complete) {
  BRepOffsetAPI_MakeOffsetShape maker;
  try {
    OCC_CATCH_SIGNALS
    maker.PerformByJoin(body, wall, 1e-7, BRepOffset_Skin, complete, false, GeomAbs_Intersection, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "offset: %s\n", failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "offset: not done, error %d\n", static_cast<int>(maker.MakeOffset().Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// A solid of the offset's closed shells (as MitCad's cavity takes them:
// geometry/src/shell_cavity.cpp, as_solid).
TopoDS_Shape as_solid(const TopoDS_Shape& shape) {
  if (TopExp_Explorer(shape, TopAbs_SOLID).More()) {
    return shape;
  }
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  bool any = false;
  for (TopExp_Explorer s(shape, TopAbs_SHELL); s.More(); s.Next()) {
    builder.Add(solid, s.Current());
    any = true;
  }
  if (!any) {
    return TopoDS_Shape();
  }
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

// The least and the greatest of the distances of a's faces each to b's faces.
void face_distances(const TopoDS_Shape& a, const TopoDS_Shape& b, double& least, double& greatest) {
  BRep_Builder    builder;
  TopoDS_Compound faces;
  builder.MakeCompound(faces);
  for (TopExp_Explorer f(b, TopAbs_FACE); f.More(); f.Next()) {
    builder.Add(faces, f.Current());
  }
  least    = 1e100;
  greatest = -1.0;
  for (TopExp_Explorer f(a, TopAbs_FACE); f.More(); f.Next()) {
    BRepExtrema_DistShapeShape distance(f.Current(), faces);
    const double               d = distance.IsDone() ? distance.Value() : -1.0;
    least                        = std::min(least, d);
    greatest                     = std::max(greatest, d);
  }
}

// Whether the solid holds the point.
bool holds(const TopoDS_Shape& solid, const gp_Pnt& p) {
  return BRepClass3d_SolidClassifier(solid, p, 1e-7).State() == TopAbs_IN;
}

// The offset checked: one closed valid shell of four faces (a valid solid of
// it, inside the body: half a wall over the body's bottom is outside it, one
// and a half walls over it inside), every face `wall` from the body's.
void check_offset(const TopoDS_Shape& body, double wall, bool complete) {
  const TopoDS_Shape offset = offset_inside(body, -wall, complete);
  CHECK(!offset.IsNull());
  if (offset.IsNull()) {
    std::printf("wall %g%s: no offset\n", wall, complete ? " (complete intersection)" : "");
    return;
  }
  const TopoDS_Shape solid = as_solid(offset);
  const int          nf    = port::count_of(offset, TopAbs_FACE);
  const int          ns    = port::count_of(offset, TopAbs_SHELL);
  const bool         valid = port::valid(offset) && !solid.IsNull() && port::valid(solid);
  double             least = 0.0, greatest = 0.0;
  face_distances(offset, body, least, greatest);
  std::printf("wall %g%s: %d faces, %d shells, valid %d, faces %.9f to %.9f from the body's\n", wall,
              complete ? " (complete intersection)" : "", nf, ns, valid ? 1 : 0, least, greatest);
  CHECK(valid);
  CHECK(ns == 1);
  CHECK(nf == 4);
  CHECK(std::abs(least - wall) < 1e-3 && std::abs(greatest - wall) < 1e-3);
  if (!solid.IsNull()) {
    CHECK(!holds(solid, gp_Pnt(0.0, 0.0, 0.5 * wall)));
    CHECK(holds(solid, gp_Pnt(0.0, 0.0, 1.5 * wall)));
  }
}

// The extrusion of the closed periodic cubic spline through the stress
// corpus' eight points (p3725's), 1000 high, its single top edge chamfered
// 128 across the top and 64 down the side.
TopoDS_Shape chamfered_band() {
  const double xy[8][2] = {{1200, 0}, {909, 606}, {0, 720}, {-909, 606}, {-1200, 0}, {-789, -526}, {0, -880}, {789, -526}};
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 8);
  for (int i = 1; i <= 8; ++i) {
    points->SetValue(i, gp_Pnt(xy[i - 1][0], xy[i - 1][1], 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1e-5);
  interpolate.Perform();
  if (!interpolate.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Edge  edge  = BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge();
  const TopoDS_Face  face  = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1000.0)).Shape();
  const TopoDS_Face  top   = planar_face_at(prism, 1000.0);
  if (top.IsNull()) {
    return TopoDS_Shape();
  }
  BRepFilletAPI_MakeChamfer chamfer(prism);
  for (TopExp_Explorer e(top, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& top_edge = TopoDS::Edge(e.Current());
    if (chamfer.Contour(top_edge) == 0) {
      chamfer.Add(128.0, 64.0, top_edge, top);
    }
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  TopExp_Explorer    s(result, TopAbs_SOLID);
  return s.More() ? s.Current() : TopoDS_Shape();
}

void test_closed_chamfer_band_at_the_seam() {
  const TopoDS_Shape body = chamfered_band();
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  // The side, the band (one closed face), the bottom and the top.
  CHECK(port::count_of(body, TopAbs_FACE) == 4);
  for (const double wall : {10.0, 77.0}) {
    check_offset(body, wall, false);
  }
  check_offset(body, 77.0, true);
}

} // namespace

MITCAD_PORT_TEST("3844", test_closed_chamfer_band_at_the_seam);
