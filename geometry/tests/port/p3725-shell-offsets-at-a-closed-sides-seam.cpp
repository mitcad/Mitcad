// SPDX-License-Identifier: MIT
// Port patch 3725: the inward offsets of two bodies whose closed side has
// its seam where a chamfer band ends or a hole opens the side (mitcad#3725,
// the stress items S1595 and S6718 traced in mitcad#3587).
//
// MitCad's closed Shell takes the body's offset inside by the wall (Skin,
// sharp joins, without the complete intersection) out of the body. Both
// offsets failed in BRepOffset_MakeOffset:
//
// - The band: a closed periodic cubic spline through eight points, extruded
//   1000, a 150 x 150 notch 500 deep at +Y, the top's outer loop chamfered
//   128 across the top and 64 down the side; offset by -77. The chamfer band
//   is two faces, both ending at the side's seam. The side's offset crosses
//   each band face's enlarged offset in a section that runs across the
//   offset side's seam, so it comes in two pieces, each ending on the seam's
//   image; at the seam's top vertex the 2d intersection of those pieces with
//   the seam's image (BRepOffset_Inter2d's RefEdgeInter) found no crossing
//   at the end of a curve, the seam's image got no vertex there and was not
//   trimmed, and the side's offset was built from the top edges alone (11
//   faces, no shell). Now an edge ending on the seam's image meets it there.
//
// - The hole: the 1 mm plate of p3442 (its outline closing at (500, 0),
//   leaning there), a hole 0.48 across and 0.5 deep centred at
//   (499.75999, 0), which breaks through the side beside its seam (a slit
//   from y = 0.0001 to 0.0478, a strip 0.0001 wide left between the seam
//   and the slit), the top offset 0.4 as MitCad's Offset Face does; offset
//   by -0.24. The hole grown by the wall takes the stretch of the top's long
//   edge next to the seam: its image, a whole closed section with its
//   vertices at the hole's crossing and at the seam's image, had both arcs
//   between them over that edge, and TrimEdge kept it whole; and the floor's
//   section crossing the seam's image came as two pieces, the one starting
//   on the seam given the crossing as an end (EdgeInter's orientation by the
//   tangents), so BRepAlgo_Loop made no piece of it and neither the side's
//   offset nor the floor's was built (the offset failed). Now the arc kept
//   is the one that runs along the edge from end to end, and a crossing at
//   the end of a section piece against a seam's image takes that end's side.
//
// Each offset is now one closed valid shell (the hole's one valid solid of
// five faces), every face lying 77 (0.24) from the body's faces.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The boolean as MitCad runs it (geometry/src/boolean.cpp), as p3442's.
TopoDS_Shape cut(const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut                op;
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(object);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(tool);
  op.SetArguments(objects);
  op.SetTools(tools);
  op.SetNonDestructive(true);
  op.SetRunParallel(true);
  op.SetCheckInverted(false);
  op.Build();
  if (!op.IsDone() || op.HasErrors()) {
    return TopoDS_Shape();
  }
  op.SimplifyResult();
  return op.Shape();
}

// The first solid of a shape (a boolean's result is a compound).
TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  TopExp_Explorer s(shape, TopAbs_SOLID);
  return s.More() ? s.Current() : TopoDS_Shape();
}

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
TopoDS_Shape offset_inside(const TopoDS_Shape& body, double wall) {
  BRepOffsetAPI_MakeOffsetShape maker;
  try {
    OCC_CATCH_SIGNALS
    maker.PerformByJoin(body, wall, 1e-7, BRepOffset_Skin, false, false, GeomAbs_Intersection, false);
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

// The offset checked: one closed valid shell (a valid solid of it) of
// `faces` faces, every face `wall` from the body's.
TopoDS_Shape check_offset(const char* what, const TopoDS_Shape& body, double wall, int faces, double within) {
  const TopoDS_Shape offset = offset_inside(body, -wall);
  CHECK(!offset.IsNull());
  if (offset.IsNull()) {
    std::printf("%s: no offset\n", what);
    return offset;
  }
  const TopoDS_Shape solid = as_solid(offset);
  const int          nf    = port::count_of(offset, TopAbs_FACE);
  const int          ns    = port::count_of(offset, TopAbs_SHELL);
  const bool         valid = port::valid(offset) && port::valid(solid);
  double             least = 0.0, greatest = 0.0;
  face_distances(offset, body, least, greatest);
  const double volume = solid.IsNull() ? 0.0 : port::volume_of(solid);
  std::printf("%s: %d faces, %d shells, valid %d, faces %.9f to %.9f from the body's, volume %.6g of %.6g\n",
              what, nf, ns, valid ? 1 : 0, least, greatest, volume, port::volume_of(body));
  CHECK(valid);
  CHECK(ns == 1);
  CHECK(nf == faces);
  CHECK(std::abs(least - wall) < within && std::abs(greatest - wall) < within);
  CHECK(volume > 0.0 && volume < port::volume_of(body));
  return offset;
}

// The extrusion of the closed periodic cubic spline through the stress
// corpus' eight points, 1000 high, with the notch at +Y, its top's outer loop
// chamfered 128 across the top and 64 down the side.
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
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-75.0, 645.0, 500.0), 150.0, 150.0, 600.0).Shape();
  const TopoDS_Shape body  = solid_of(cut(prism, notch));
  const TopoDS_Face  top   = body.IsNull() ? TopoDS_Face() : planar_face_at(body, 1000.0);
  if (top.IsNull()) {
    return TopoDS_Shape();
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  for (TopExp_Explorer e(top, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& top_edge = TopoDS::Edge(e.Current());
    if (chamfer.Contour(top_edge) == 0) {
      chamfer.Add(128.0, 64.0, top_edge, top);
    }
  }
  return solid_of(port::built(chamfer, "chamfer"));
}

void test_chamfer_band_ending_at_the_seam() {
  const TopoDS_Shape body = chamfered_band();
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  // The band's two faces, the side, the bottom, the top, the notch's three
  // walls and floor and the band's three faces along the notch's edges.
  CHECK(port::count_of(body, TopAbs_FACE) == 12);
  check_offset("the chamfer band at the seam, offset 77 inside", body, 77.0, 12, 1e-3);
}

// The plate of p3442 (its outline the clamped cubic B-spline closing at
// (500, 0)), 1 mm thick.
TopoDS_Shape plate() {
  const double knots[9] = {0, 0.06880783975396905, 0.2516492871986325, 0.43449073464329596, 0.503298574397265,
                           0.59161088756643943, 0.75164928719863255, 0.91168768683082557, 1};
  const double xy[11][2] = {{500, 2.6175130485686526e-17},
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
  NCollection_Array1<double> k(1, 9);
  NCollection_Array1<int>    m(1, 9);
  for (int i = 1; i <= 9; ++i) {
    k(i) = knots[i - 1];
    m(i) = (i == 1 || i == 9) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> poles(1, 11);
  for (int i = 1; i <= 11; ++i) {
    poles(i) = gp_Pnt(xy[i - 1][0], xy[i - 1][1], 0.0);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, k, m, 3);
  const TopoDS_Edge                    edge  = BRepBuilderAPI_MakeEdge(curve).Edge();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

// The plate with the hole centred at (499.75999, 0), its top offset 0.4 as
// MitCad's Offset Face does (p3442's body).
TopoDS_Shape holed_plate() {
  const TopoDS_Shape hole =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(499.75999, 0.0, 0.5), gp::DZ()), 0.24, 0.5).Shape();
  const TopoDS_Shape body = solid_of(cut(plate(), hole));
  const TopoDS_Face  top  = body.IsNull() ? TopoDS_Face() : planar_face_at(body, 1.0);
  if (top.IsNull()) {
    return TopoDS_Shape();
  }
  BRepOffset_MakeOffset maker;
  maker.Initialize(body, 0.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
  maker.SetOffsetOnFace(top, 0.4);
  try {
    OCC_CATCH_SIGNALS
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "offset of the top: %s\n", failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    return TopoDS_Shape();
  }
  return solid_of(maker.Shape());
}

void test_hole_opening_the_side_beside_the_seam() {
  const TopoDS_Shape body = holed_plate();
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  CHECK(port::count_of(body, TopAbs_FACE) == 5);
  // The side, the bottom, the top, the hole's wall and floor.
  const TopoDS_Shape offset =
    check_offset("the hole opening the side beside the seam, offset 0.24 inside", body, 0.24, 5, 1e-6);
  CHECK(!offset.IsNull() && port::count_of(offset, TopAbs_SOLID) == 1);
  // The hole grown by the wall: its floor at 0.26.
  CHECK(!offset.IsNull() && !planar_face_at(offset, 0.26).IsNull());
}

} // namespace

MITCAD_PORT_TEST("3725", test_chamfer_band_ending_at_the_seam);
MITCAD_PORT_TEST("3725", test_hole_opening_the_side_beside_the_seam);
