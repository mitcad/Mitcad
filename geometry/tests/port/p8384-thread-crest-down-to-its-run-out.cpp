// SPDX-License-Identifier: MIT
// Port patch 8384 (W-384): a thread's crest rounded down to its run-out, whose flank
// goes on from the thread's all but tangentially. The rounding ends where the run-out's
// plane cuts it a turn back, with a small face on that plane, and the crest stays sharp
// from there on (port patch 0790). Its contact on the thread's flank starts on that
// plane: where the contact's curve began a few 1e-6 inside, the end was not found, and
// the rounding ran on down to the run-out.
//
// On which side the curve begins hangs on where round the post the thread starts. The
// reported post of radius 22 at five places, at one of which (1.5) it was right; a slimmer
// one, whose flank and run-out meet at a steeper crease, so that it failed before port patch
// 8255 too; and both turned upside down, a left-hand thread.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <NCollection_Map.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

const double     kTurn  = 2.0 * std::acos(-1.0);
constexpr double kPitch = 1.5;
constexpr double kFoot  = 0.25; // the lower crest's height where the thread starts

struct Case {
  double radius; // the post's
  double start;  // the angle round it where the thread starts
  double ball;
  bool   upside_down = false;
};

struct Outcome {
  bool   valid = false;
  int    caps  = 0;   // small faces on the run-out's plane
  double sharp = 0.0; // the length of the crest left sharp
};

TopoDS_Wire groove(const Case& c) {
  const auto at = [&](double r, double z) { return gp_Pnt(r * std::cos(c.start), r * std::sin(c.start), z); };
  return BRepBuilderAPI_MakePolygon(at(c.radius + 0.5, 0.0), at(c.radius - 0.9, 0.7), at(c.radius + 0.5, 1.4), true).Wire();
}

TopoDS_Shape cut(const TopoDS_Shape& body, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut operation(body, tool);
  operation.SimplifyResult();
  return operation.Shape();
}

// The post, a groove of two turns and a half up through its top, and the groove's
// start carried on level along the tangent backwards.
TopoDS_Shape body_of(const Case& c) {
  const TopoDS_Shape post =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -3.0), gp::DZ(), gp::DX()), c.radius, 6.6).Shape();
  const gp_Ax3 axes(gp_Pnt(0.0, 0.0, 0.7), gp::DZ(), gp_Dir(std::cos(c.start), std::sin(c.start), 0.0));
  const occ::handle<Geom_CylindricalSurface> around = new Geom_CylindricalSurface(axes, c.radius - 0.2);
  const gp_Vec2d                             turn(kTurn, kPitch);
  const occ::handle<Geom2d_Line>             line = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(turn));
  TopoDS_Edge helix = BRepBuilderAPI_MakeEdge(line, around, 0.0, 2.5 * turn.Magnitude()).Edge();
  BRepLib::BuildCurves3d(helix, 1.0e-7, GeomAbs_C1, 14, 80);
  const TopoDS_Wire           spine = BRepBuilderAPI_MakeWire(helix).Wire();
  BRepOffsetAPI_MakePipeShell pipe(spine);
  pipe.SetTolerance(1.0e-6, 1.0e-6, 1.0e-2);
  pipe.SetMode(gp::DZ());
  pipe.SetTransitionMode(BRepBuilderAPI_RightCorner);
  TopoDS_Vertex first, last;
  TopExp::Vertices(spine, first, last);
  pipe.Add(groove(c), first, false, false);
  pipe.Build();
  if (!pipe.IsDone() || !pipe.MakeSolid()) {
    return TopoDS_Shape();
  }
  TopoDS_Solid thread = TopoDS::Solid(TopExp_Explorer(pipe.Shape(), TopAbs_SOLID).Current());
  BRepLib::OrientClosedSolid(thread);
  const gp_Vec       back(8.0 * std::sin(c.start), -8.0 * std::cos(c.start), 0.0);
  const TopoDS_Shape run_out = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(groove(c)).Face(), back).Shape();
  const TopoDS_Shape body    = cut(cut(post, thread), run_out);
  if (!c.upside_down) {
    return body;
  }
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()));
  return BRepBuilderAPI_Transform(body, mirror, true).Shape();
}

bool along_crest(const Case& c, const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  for (int k = 0; k <= 4; ++k) {
    const gp_Pnt p     = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 4);
    const double z     = c.upside_down ? -p.Z() : p.Z();
    const double turns = (std::atan2(p.Y(), p.X()) - c.start) / kTurn;
    if (std::abs(std::hypot(p.X(), p.Y()) - c.radius) > 1e-4
        || std::abs(std::remainder(z - kFoot - kPitch * turns, kPitch)) > 1e-4) {
      return false;
    }
  }
  return true;
}

// How far before the start, in radians, the crest a turn up comes out of the run-out's
// plane, which rises 1 in 2 inwards from the crest's tangent at the start.
double angle_of_the_cut(const Case& c) {
  double phi = 0.5;
  for (int i = 0; i < 100; ++i) {
    const double off = kPitch * (kTurn - phi) / kTurn - 0.5 * c.radius * (1.0 - std::cos(phi));
    phi += off / (kPitch / kTurn + 0.5 * c.radius * std::sin(phi));
  }
  return phi;
}

Outcome rounded(const Case& c) {
  Outcome                                                out;
  const TopoDS_Shape                                     body = body_of(c);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> crest;
  for (const TopoDS_Edge& edge : port::edges_where(body, [](const gp_Pnt&) { return true; })) {
    if (along_crest(c, edge)) {
      crest.Add(edge);
    }
  }
  if (crest.IsEmpty()) {
    return out;
  }
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.StopChainsAtTurns(crest);
  for (NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>::Iterator it(crest); it.More(); it.Next()) {
    if (fillet.Contour(TopoDS::Edge(it.Key())) == 0) {
      fillet.Add(c.ball, TopoDS::Edge(it.Key()));
    }
  }
  const TopoDS_Shape result = port::built(fillet, "fillet");
  if (result.IsNull()) {
    return out;
  }
  out.valid = port::valid(result);
  for (const TopoDS_Edge& edge : port::edges_where(result, [](const gp_Pnt&) { return true; })) {
    if (along_crest(c, edge)) {
      GProp_GProps props;
      BRepGProp::LinearProperties(edge, props);
      out.sharp += props.Mass();
    }
  }
  const gp_Dir plane(0.5 * std::cos(c.start), 0.5 * std::sin(c.start), c.upside_down ? -1.0 : 1.0);
  for (TopExp_Explorer it(result, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    GProp_GProps              props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    if (surface.GetType() == GeomAbs_Plane && surface.Plane().Axis().Direction().IsParallel(plane, 1e-6)
        && props.Mass() < 0.05) {
      ++out.caps;
    }
  }
  return out;
}

void check(const Case& c) {
  const Outcome out      = rounded(c);
  const double  expected = c.radius * (kTurn - angle_of_the_cut(c));
  std::printf("post %g, start %g, ball %g%s: valid %d, %d faces on the run-out's plane, %.4f of the crest sharp, expected "
              "%.4f\n",
              c.radius, c.start, c.ball, c.upside_down ? ", upside down" : "", out.valid, out.caps, out.sharp, expected);
  CHECK(out.valid);
  CHECK(out.caps == 1);
  CHECK(std::abs(out.sharp - expected) < 1e-3 * expected);
}

void test_reported_post() {
  for (const double start : {1.3, 1.4, 1.5, 1.7, 2.3}) {
    check({22.0, start, 0.15});
  }
}

void test_slimmer_post() {
  for (const double start : {1.1, 1.4, 1.5, 1.7}) {
    check({12.0, start, 0.2});
  }
}

void test_upside_down() {
  for (const double start : {1.4, 1.7}) {
    check({22.0, start, 0.15, true});
    check({12.0, start, 0.2, true});
  }
}

MITCAD_PORT_TEST("8384", test_reported_post);
MITCAD_PORT_TEST("8384", test_slimmer_post);
MITCAD_PORT_TEST("8384", test_upside_down);

} // namespace
