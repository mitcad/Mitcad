// SPDX-License-Identifier: MIT
// Port patch 3880: faces that met only at a vertex, moved apart by the
// offset, get the edge between them (mitcad#3880).
//
// The outer half of a printed hinge: a plate with a knuckle (a disc of
// radius 8 and a wedge down to the plate's bottom between lines tangent to
// it) along one end, the knuckle's profile cut out of its first half and a
// tapered pin hole in the second. The flat top meets the knuckle's cylinder
// and the cut's cylinder (one surface) at one corner, where the knuckle's
// end face meets them too: the top and the end face share only that
// vertex. MitCad's Offset Face moves the end face and the cut (Skin, sharp
// joins, without the complete intersection): the top's edges on the
// knuckle and on the widened cut become parallel lines 0.3 apart, and the
// offset joined them through one vertex of 0.225 tolerance, with no edge
// between the top and the end face. Now the two faces are intersected
// (faces round a vertex not all given one offset) and the images of the
// top's edges meet that edge at its ends: the top gets a 0.3 edge with
// exact vertices.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The top's height as the reported stand's sketch has it, and the wedge's
// corners: where its sides touch the disc and where they meet the bottom.
constexpr double kTop    = 7.9999999999999964;
constexpr double kTouchX = 6.553216354313116;
constexpr double kTouchZ = 3.4113885091916276;
constexpr double kFootX  = 4.164536404415152;

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The knuckle's profile between y0 and y1.
TopoDS_Shape knuckle(double y0, double y1) {
  const TopoDS_Shape disc =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, y0, kTop), gp_Dir(0.0, 1.0, 0.0)), 8.0, y1 - y0).Shape();
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(-kTouchX, y0, kTouchZ), gp_Pnt(kTouchX, y0, kTouchZ),
                                     gp_Pnt(kFootX, y0, 0.0), gp_Pnt(-kFootX, y0, 0.0), true);
  const TopoDS_Face  face  = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape wedge = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, y1 - y0, 0.0)).Shape();
  return unified(BRepAlgoAPI_Fuse(disc, wedge).Shape());
}

// The plate x 0..40, y 0..20, z 0..kTop with the knuckle along x = 0, the
// knuckle's profile cut out of y 0..10 and the pin hole (radius 4 at
// y = 10, tapered 35 degrees to y = 14).
TopoDS_Shape hinge_half() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 40.0, 20.0, kTop).Shape();
  TopoDS_Shape       body  = unified(BRepAlgoAPI_Fuse(plate, knuckle(0.0, 20.0)).Shape());
  body                     = unified(BRepAlgoAPI_Cut(body, knuckle(0.0, 10.0)).Shape());
  const double       tip   = 4.0 - 4.0 * std::tan(35.0 * std::acos(-1.0) / 180.0);
  const TopoDS_Shape pin =
      BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 10.0, kTop), gp_Dir(0.0, 1.0, 0.0)), 4.0, tip, 4.0).Shape();
  return unified(BRepAlgoAPI_Cut(body, pin).Shape());
}

double distance(const TopoDS_Shape& a, const gp_Pnt& p) {
  BRepExtrema_DistShapeShape d(a, BRepBuilderAPI_MakeVertex(p).Vertex());
  return d.IsDone() ? d.Value() : 1e100;
}

// The face of the shape nearest to p.
TopoDS_Face face_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  TopoDS_Face found;
  double      best = 1e100;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const double d = distance(f.Current(), p);
    if (d < best) {
      best  = d;
      found = TopoDS::Face(f.Current());
    }
  }
  return found;
}

// One move: `s` 1 for the body, -1 for its mirror image in y; the end
// face (and the pin hole's end) moved by `end`, the cut's wedge side and
// cylinder by `cut` (0: not moved); the top's edges, its step's length (0:
// none) and the volume expected.
void check_move(const TopoDS_Shape& body, double s, double end, double cut, int top_edges, double step,
                double expected_volume) {
  BRepOffset_MakeOffset maker;
  maker.Initialize(body, 0.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
  if (end != 0.0) {
    maker.SetOffsetOnFace(face_at(body, gp_Pnt(0.0, s * 10.0, 2.0)), end);
    maker.SetOffsetOnFace(face_at(body, gp_Pnt(0.0, s * 14.0, kTop)), end);
  }
  if (cut != 0.0) {
    maker.SetOffsetOnFace(face_at(body, gp_Pnt(5.35887, s * 5.0, 1.70569)), cut);
    maker.SetOffsetOnFace(face_at(body, gp_Pnt(7.6298, s * 5.0, 5.5944)), cut);
  }
  try {
    OCC_CATCH_SIGNALS
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "offset: %s\n", failure.what());
  }
  const bool done = maker.IsDone() && !maker.Shape().IsNull();
  CHECK(done);
  if (!done) {
    std::printf("s %g, end %g, cut %g: no offset\n", s, end, cut);
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  const TopoDS_Face  top    = face_at(result, gp_Pnt(20.0, s * 15.0, kTop));
  const int          edges  = port::count_of(top, TopAbs_EDGE);
  // The top's edge through the step's middle, shorter than 1.
  const gp_Pnt middle(8.0 - 0.5 * cut, s * (10.0 - end), kTop);
  double       length = 0.0;
  for (TopExp_Explorer e(top, TopAbs_EDGE); e.More(); e.Next()) {
    GProp_GProps props;
    BRepGProp::LinearProperties(e.Current(), props);
    if (distance(e.Current(), middle) < 1e-6 && props.Mass() < 1.0) {
      length = props.Mass();
    }
  }
  double vertex_tolerance = 0.0;
  for (TopExp_Explorer v(result, TopAbs_VERTEX); v.More(); v.Next()) {
    vertex_tolerance = std::max(vertex_tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
  }
  const bool   valid  = port::valid(result);
  const double volume = port::volume_of(result);
  std::printf("s %g, end %g, cut %g: valid %d, %d shells, %d faces, volume %.4f, largest vertex tolerance %g, "
              "the top's edges %d, step %.6f\n",
              s, end, cut, valid ? 1 : 0, port::count_of(result, TopAbs_SHELL), port::count_of(result, TopAbs_FACE),
              volume, vertex_tolerance, edges, length);
  CHECK(valid);
  CHECK(std::abs(volume - expected_volume) < 1e-3); // mm3
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 12);
  CHECK(vertex_tolerance < 1e-5);
  CHECK(edges == top_edges);
  CHECK(std::abs(length - step) < 1e-6);
}

void test_faces_met_at_a_vertex_moved_apart() {
  const TopoDS_Shape body = hinge_half();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 12);
  if (!port::valid(body)) {
    return;
  }
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)));
  const TopoDS_Shape mirrored = BRepBuilderAPI_Transform(body, mirror, true).Shape();
  // As the reported stand's OffsetFace1: both into the body.
  check_move(body, 1.0, -0.3, -0.3, 6, 0.3, 7235.5378);
  // Its mirror image, whose faces are reversed.
  check_move(mirrored, -1.0, -0.3, -0.3, 6, 0.3, 7235.5378);
  // Both out of the body, and the end in while the cut goes out.
  check_move(body, 1.0, 0.3, 0.3, 6, 0.3, 7386.1508);
  check_move(body, 1.0, -0.3, 0.3, 6, 0.3, 7291.4758);
  // The cut alone: the top and the end face stay, and still come apart.
  check_move(body, 1.0, 0.0, -0.3, 6, 0.3, 7285.0590);
  // The end face alone: the top's edges stay in line, with no step.
  check_move(body, 1.0, -0.3, 0.0, 5, 0.0, 7263.4654);
}

} // namespace

MITCAD_PORT_TEST("3880", test_faces_met_at_a_vertex_moved_apart);
